//! Saving with the Ace's own ROM, exporting, and loading the export.

#[path = "../../emu198x-machine-jupiter-ace/tests/support/mod.rs"]
#[allow(dead_code)] // the machine crate's tests use the rest
mod support;

use emu198x_machine_jupiter_ace::JupiterAce;
use emu198x_runtime_jupiter_ace::{JupiterAceRuntime, Model};
use emu198x_shell::MachineCore;
use support::{enter, rom, run, screen};

fn booted() -> JupiterAceRuntime {
    let mut runtime = JupiterAceRuntime::new(Model::Ace3k, rom()).expect("runtime");
    run(ace(&mut runtime), 100);
    runtime
}

fn ace(runtime: &mut JupiterAceRuntime) -> &mut JupiterAce {
    runtime.machine_mut().expect("machine")
}

#[test]
#[ignore = "FIXTURE: needs an 8 KB Jupiter Ace Forth ROM — run with --ignored"]
fn saved_programs_export_and_load_again() {
    let mut saver = booted();
    enter(ace(&mut saver), ": zip 6 7 0 0 . . . . ;");
    run(ace(&mut saver), 5);
    enter(ace(&mut saver), "save tape");
    run(ace(&mut saver), 200);

    // Save the state in the middle of the header's leader and carry on in
    // another machine.
    assert_eq!(saver.recorded_files(), 0);
    let state = saver.snapshot().expect("saves");
    let mut saver = JupiterAceRuntime::blank(Model::Ace3k);
    saver.restore(&state).expect("loads");
    run(ace(&mut saver), 300);
    assert_eq!(saver.recorded_files(), 1);

    // A second file, straight from memory: the ROM's first 16 bytes.
    enter(ace(&mut saver), "0 16 bsave rom");
    run(ace(&mut saver), 500);
    assert_eq!(saver.recorded_files(), 2);
    let tape = saver.recorded_tape().expect("exports");
    assert_eq!(tape[tape.len() - 17..tape.len() - 1], rom()[..16]);

    let mut loader = booted();
    loader.insert_tape(&tape).expect("mounts");
    enter(ace(&mut loader), "load tape");
    ace(&mut loader).cassette_mut().player.play();
    run(ace(&mut loader), 450);
    enter(ace(&mut loader), "zip");
    run(ace(&mut loader), 10);
    let screen = screen(ace(&mut loader));
    assert!(screen.contains("0 0 7 6"), "{screen}");
}
