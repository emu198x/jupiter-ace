//! The cassette slot, transport and saved states, without a ROM.

use emu198x_runtime_jupiter_ace::{JupiterAceRuntime, Model, TAPE_SLOT};
use emu198x_shell::{
    ControlCommand, MachineCore, MachineError, MediaImage, MediaKind, MediaSet,
    MediaTransportAction, MediaTransportCommand, ResetKind,
};

/// `CREATE zip`, then `SAVE tape`, as the Ace's own ROM wrote it.
const TAPE: &[u8] = &[
    0x1a, 0x00, 0x00, 0x74, 0x61, 0x70, 0x65, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x0a, 0x00, 0x51,
    0x3c, 0x58, 0x3c, 0x4c, 0x3c, 0x4c, 0x3c, 0x4f, 0x3c, 0x5b, 0x3c, 0x17, //
    0x0b, 0x00, 0x5a, 0x49, 0xd0, 0x07, 0x00, 0x49, 0x3c, 0x03, 0xec, 0x0f, 0x51,
];

/// `DI`, then a jump to itself.
fn runtime() -> JupiterAceRuntime {
    let mut rom = vec![0; 0x2000];
    rom[..4].copy_from_slice(&[0xf3, 0xc3, 0x01, 0x00]);
    JupiterAceRuntime::new(Model::Ace3k, rom).expect("runtime")
}

fn mount(
    runtime: &mut JupiterAceRuntime,
    slot: &'static str,
    bytes: &[u8],
) -> Result<(), MachineError> {
    let mut media = MediaSet::new();
    media.push(MediaImage::new(slot, MediaKind::Tape, bytes));
    runtime.load_media(&media)
}

fn transport(
    runtime: &mut JupiterAceRuntime,
    slot: &'static str,
    action: MediaTransportAction,
) -> Result<(), MachineError> {
    runtime.command(&ControlCommand::MediaTransport(MediaTransportCommand::new(
        slot, action,
    )))
}

fn run(runtime: &mut JupiterAceRuntime, frames: u32) {
    let machine = runtime.machine_mut().expect("machine");
    for _ in 0..frames {
        machine.run_frame();
    }
}

fn position(runtime: &JupiterAceRuntime) -> usize {
    let machine = runtime.machine().expect("machine");
    machine.cassette().player.span_index()
}

#[test]
fn a_tape_waits_for_play_and_stops_where_it_is() {
    let mut runtime = runtime();
    mount(&mut runtime, TAPE_SLOT, TAPE).expect("mounts");
    run(&mut runtime, 5);
    assert_eq!(position(&runtime), 0);

    transport(&mut runtime, TAPE_SLOT, MediaTransportAction::Start).expect("starts");
    run(&mut runtime, 5);
    let reached = position(&runtime);
    assert!(reached > 0);

    transport(&mut runtime, TAPE_SLOT, MediaTransportAction::Stop).expect("stops");
    run(&mut runtime, 5);
    assert_eq!(position(&runtime), reached);
}

#[test]
fn play_at_the_end_starts_the_tape_again() {
    let mut runtime = runtime();
    mount(&mut runtime, TAPE_SLOT, TAPE).expect("mounts");
    transport(&mut runtime, TAPE_SLOT, MediaTransportAction::Start).expect("starts");
    let player = &mut runtime
        .machine_mut()
        .expect("machine")
        .cassette_mut()
        .player;
    player.advance_tstates(u32::MAX);
    assert!(!player.is_playing());
    transport(&mut runtime, TAPE_SLOT, MediaTransportAction::Start).expect("starts again");
    run(&mut runtime, 1);
    let player = &runtime.machine().expect("machine").cassette().player;
    assert!(player.is_playing());
    assert!(player.span_index() < 100);
}

#[test]
fn a_reset_rewinds_the_tape_but_leaves_it_in() {
    let mut runtime = runtime();
    mount(&mut runtime, TAPE_SLOT, TAPE).expect("mounts");
    transport(&mut runtime, TAPE_SLOT, MediaTransportAction::Start).expect("starts");
    run(&mut runtime, 5);
    runtime.reset(ResetKind::Hard);
    let player = &runtime.machine().expect("machine").cassette().player;
    assert!(player.has_tape() && !player.is_playing());
    assert_eq!(player.span_index(), 0);
}

#[test]
fn a_saved_state_resumes_in_the_middle_of_the_tape() {
    let mut original = runtime();
    mount(&mut original, TAPE_SLOT, TAPE).expect("mounts");
    transport(&mut original, TAPE_SLOT, MediaTransportAction::Start).expect("starts");
    run(&mut original, 5);
    let saved = original.snapshot().expect("saves");

    let mut restored = runtime();
    restored.restore(&saved).expect("loads");
    assert_eq!(restored.snapshot().expect("saves"), saved);
    run(&mut original, 5);
    run(&mut restored, 5);
    assert_eq!(
        restored.snapshot().expect("saves"),
        original.snapshot().expect("saves")
    );
    assert!(position(&restored) > 0);
}

#[test]
fn bad_tapes_and_slots_are_refused() {
    let mut runtime = runtime();
    for bytes in [&[][..], &TAPE[..TAPE.len() - 1]] {
        assert!(matches!(
            mount(&mut runtime, TAPE_SLOT, bytes),
            Err(MachineError::InvalidMedia { .. })
        ));
    }
    assert!(matches!(
        mount(&mut runtime, "tape-2", TAPE),
        Err(MachineError::UnknownMediaSlot { .. })
    ));
    assert!(matches!(
        transport(&mut runtime, "tape-2", MediaTransportAction::Start),
        Err(MachineError::UnknownMediaSlot { .. })
    ));
    let mut blank = JupiterAceRuntime::blank(Model::Ace3k);
    assert!(transport(&mut blank, TAPE_SLOT, MediaTransportAction::Start).is_err());
}

/// A machine whose program copies the EAR input to the MIC output for ever:
/// `DI`, then `IN A,($FE)`, `RRA` twice, `OUT ($FE),A` and a jump back.
fn copier() -> JupiterAceRuntime {
    let mut rom = vec![0; 0x2000];
    rom[..9].copy_from_slice(&[0xf3, 0xdb, 0xfe, 0x1f, 0x1f, 0xd3, 0xfe, 0x18, 0xf8]);
    JupiterAceRuntime::new(Model::Ace3k, rom).expect("runtime")
}

#[test]
fn a_recording_survives_a_saved_state_and_a_reset_and_exports() {
    let mut before = copier();
    mount(&mut before, TAPE_SLOT, TAPE).expect("mounts");
    transport(&mut before, TAPE_SLOT, MediaTransportAction::Start).expect("starts");
    run(&mut before, 256);
    let header = 8193..8193 + 27 * 16;
    assert!(header.contains(&position(&before)), "in the header's bytes");
    assert_eq!(before.recorded_files(), 0);

    let mut after = copier();
    after
        .restore(&before.snapshot().expect("saves"))
        .expect("loads");
    run(&mut after, 60);
    assert_eq!(after.recorded_files(), 1);
    assert_eq!(after.export_media(TAPE_SLOT, "tap").expect("exports"), TAPE);

    after.reset(ResetKind::Hard);
    assert_eq!(after.recorded_files(), 1);
}

#[test]
fn there_is_nothing_to_export_before_a_save_or_in_another_format() {
    let mut runtime = runtime();
    mount(&mut runtime, TAPE_SLOT, TAPE).expect("mounts");
    assert!(matches!(
        runtime.export_media(TAPE_SLOT, "tap"),
        Err(MachineError::InvalidMedia { .. })
    ));
    assert!(runtime.export_media(TAPE_SLOT, "wav").is_err());
    assert!(matches!(
        runtime.export_media("tape-2", "tap"),
        Err(MachineError::UnknownMediaSlot { .. })
    ));
}
