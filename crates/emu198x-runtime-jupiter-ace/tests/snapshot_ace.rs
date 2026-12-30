//! `.ace` snapshot loading for the Jupiter Ace (#279).
//!
//! Format: the Jupiter Ace Resource Site, "FAQ: ACE snapshot file format" <https://jupiter-ace.co.uk/faq_ace_snapshot_format.html>.

#[path = "../../emu198x-machine-jupiter-ace/tests/support/mod.rs"]
#[allow(dead_code)] // the machine crate's tests use the rest
mod support;

use std::env;
use std::fs;
use std::path::PathBuf;

use emu198x_runtime_jupiter_ace::{JupiterAceRuntime, Model};
use emu198x_shell::{MachineCore, MediaImage, MediaKind, MediaSet};

fn bios() -> Option<Vec<u8>> {
    if let Ok(p) = env::var("EMU198X_JUPITER_ACE_BIOS") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(fs::read(p).expect("read BIOS"));
        }
    }
    let home = env::var("HOME").ok()?;
    let p = PathBuf::from(home).join(".emu198x/roms/jupiter-ace/ace.rom");
    p.exists().then(|| fs::read(p).expect("read BIOS"))
}

/// Encode a decoded image back into the container, so a test can build one
/// without shipping a copyrighted snapshot.
fn encode(image: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < image.len() {
        let byte = image[i];
        let mut run = 1;
        while i + run < image.len() && image[i + run] == byte && run < 240 {
            run += 1;
        }
        if run >= 3 || byte == 0xED {
            out.extend_from_slice(&[0xED, run as u8, byte]);
        } else {
            out.extend(std::iter::repeat_n(byte, run));
        }
        i += run;
    }
    out.extend_from_slice(&[0xED, 0x00]);
    out
}

fn runtime_with(image: &[u8]) -> JupiterAceRuntime {
    let Some(rom) = bios() else {
        panic!("Jupiter Ace ROM not found at ~/.emu198x/roms/jupiter-ace/ace.rom");
    };
    runtime_on(rom, image)
}

fn runtime_on(rom: Vec<u8>, image: &[u8]) -> JupiterAceRuntime {
    let mut runtime = JupiterAceRuntime::new(Model::Ace16k, rom).expect("build runtime");
    let ace = encode(image);
    let mut media = MediaSet::new();
    media.push(MediaImage::new("snapshot-1", MediaKind::Snapshot, &ace));
    runtime.load_media(&media).expect("snapshot is accepted");
    runtime
}

#[test]
#[ignore = "FIXTURE: needs the Jupiter Ace ROM — run with --ignored"]
fn a_snapshot_lands_in_the_right_banks() {
    // $2000-$7FFF. Distinct markers per bank, including in the shadow ranges
    // the file carries but the hardware aliases away.
    let mut image = vec![0u8; 0x6000];
    image[0x0000] = 0xC0; // $2000 — ACE32 config, must NOT survive
    image[0x0400] = 0x41; // $2400 — real video RAM
    image[0x0800] = 0xC1; // $2800 — char shadow, must NOT survive
    image[0x0C00] = 0x42; // $2C00 — real character RAM
    image[0x1000] = 0xC2; // $3000 — mirror, must NOT survive
    image[0x1C00] = 0x43; // $3C00 — real working RAM
    image[0x2000] = 0x44; // $4000 — expansion RAM
    // PC into ROM so the resumed machine runs somewhere sane.
    image[0x0100 + 7 * 4..0x0100 + 7 * 4 + 4].copy_from_slice(&[0xBD, 0x04, 0x07, 0x07]);

    let runtime = runtime_with(&image);
    let machine = runtime.machine().expect("machine");

    assert_eq!(machine.peek(0x2400), 0x41, "video RAM");
    assert_eq!(
        machine.peek(0x2000),
        0x41,
        "the $2000 alias reads video RAM, not the config block it held in the file"
    );
    assert_eq!(machine.peek(0x2C00), 0x42, "character RAM");
    assert_eq!(machine.peek(0x3C00), 0x43, "working RAM");
    assert_eq!(
        machine.peek(0x3000),
        0x43,
        "the $3000 mirror collapses onto $3C00"
    );
    assert_eq!(machine.peek(0x4000), 0x44, "expansion RAM");
}

#[test]
#[ignore = "FIXTURE: needs the Jupiter Ace ROM — run with --ignored"]
fn the_register_block_is_restored() {
    let mut image = vec![0u8; 0x6000];
    // Upper halves non-zero, as real files have them.
    for (slot, value) in [(5usize, 0x04C8u16), (7, 0x04BD), (6, 0x7FFE), (4, 0x3C00)] {
        let at = 0x0100 + slot * 4;
        image[at..at + 2].copy_from_slice(&value.to_le_bytes());
        image[at + 2..at + 4].copy_from_slice(&[0x07, 0x07]);
    }
    let runtime = runtime_with(&image);
    let regs = &runtime.machine().expect("machine").cpu().regs;

    assert_eq!(regs.iy, 0x04C8, "IY is the FORTH inner interpreter");
    assert_eq!(regs.pc, 0x04BD);
    assert_eq!(regs.sp, 0x7FFE);
    assert_eq!(regs.ix, 0x3C00, "IX is the system-variable base");
}

#[test]
fn the_interrupt_state_is_restored() {
    let mut image = vec![0u8; 0x6000];
    // IM, IFF1, IFF2, I and R, with the unrelated upper bytes real files have.
    for (slot, value) in [(12, 1), (13, 1), (14, 1), (15, 0x3E), (16, 0x59)] {
        let at = 0x0100 + slot * 4;
        image[at..at + 4].copy_from_slice(&[value, 0x07, 0x07, 0x07]);
    }
    let runtime = runtime_on(vec![0; 0x2000], &image);
    let regs = &runtime.machine().expect("machine").cpu().regs;

    assert_eq!((regs.im, regs.iff1, regs.iff2), (1, true, true));
    assert_eq!((regs.i, regs.r), (0x3E, 0x59));
}

#[test]
#[ignore = "FIXTURE: needs the Jupiter Ace ROM — run with --ignored"]
fn a_malformed_image_is_rejected_at_the_slot_boundary() {
    let Some(rom) = bios() else {
        panic!("Jupiter Ace ROM not found");
    };
    let mut runtime = JupiterAceRuntime::new(Model::Ace16k, rom).expect("build runtime");
    let mut media = MediaSet::new();
    // Decodes to 3 bytes, which is not a legal .ace length.
    media.push(MediaImage::new(
        "snapshot-1",
        MediaKind::Snapshot,
        &[0x01, 0x02, 0x03, 0xED, 0x00],
    ));
    let error = runtime.load_media(&media).expect_err("illegal length");
    assert!(
        matches!(error, emu198x_shell::MachineError::InvalidMedia { ref slot, .. } if slot == "snapshot-1")
    );
}

/// A `.ace` file that stops at `$7FFF`, from a machine whose RAM went on.
fn stack_past_the_file(ramtop: u16, sp: u16, pc: u16) -> Vec<u8> {
    let mut image = vec![0u8; 0x6000];
    image[0x0080..0x0082].copy_from_slice(&ramtop.to_le_bytes());
    for (slot, value) in [(6usize, sp), (7, pc)] {
        let at = 0x0100 + slot * 4;
        image[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    encode(&image)
}

#[test]
fn the_prompts_lost_stack_word_is_put_back() {
    let ace = stack_past_the_file(0xC000, 0xBFFE, 0x059B);
    let blank = |model| JupiterAceRuntime::new(model, vec![0; 0x2000]).expect("build runtime");

    let mut large = blank(Model::Ace48k);
    large.load_ace_snapshot(&ace).expect("loads");
    let machine = large.machine().expect("machine");
    assert_eq!([machine.peek(0xBFFE), machine.peek(0xBFFF)], [0xF7, 0x04]);

    let error = blank(Model::Ace16k)
        .load_ace_snapshot(&ace)
        .expect_err("no RAM for the stack");
    assert!(error.contains("48 KB model"), "{error}");
}

#[test]
fn a_stack_that_cannot_be_put_back_is_refused() {
    // More than one word is missing, or the ROM isn't waiting for a key.
    for (ramtop, sp, pc) in [(0, 0xFFF8, 0x04BD), (0xC000, 0xBFFE, 0x04BD)] {
        let mut runtime =
            JupiterAceRuntime::new(Model::Ace48k, vec![0; 0x2000]).expect("build runtime");
        let error = runtime
            .load_ace_snapshot(&stack_past_the_file(ramtop, sp, pc))
            .expect_err("its stack is gone");
        assert!(error.contains("past the end of the file"), "{error}");
    }
}

#[test]
#[ignore = "FIXTURE: needs the Jupiter Ace ROM — run with --ignored"]
fn a_snapshot_without_its_stack_goes_on_at_the_prompt() {
    let mut source = JupiterAceRuntime::new(Model::Ace48k, support::rom()).expect("runtime");
    let machine = source.machine_mut().expect("machine");
    support::run(machine, 100);
    support::enter(machine, ": nine 9 . ;");
    support::run(machine, 20);

    let mut image: Vec<u8> = (0x2000..0x8000).map(|addr| machine.peek(addr)).collect();
    image[0x0080..0x0082].fill(0); // RAM runs to $FFFF.
    let r = &machine.cpu().regs;
    let interrupts = [r.im, u8::from(r.iff1), u8::from(r.iff2), r.i, r.r].map(u16::from);
    let registers = [r.af, r.bc, r.de, r.hl, r.ix, r.iy, r.sp, r.pc];
    assert_eq!(r.sp, 0xFFFE, "one word on the stack");
    let spares = [r.af_alt, r.bc_alt, r.de_alt, r.hl_alt];
    for (slot, value) in registers
        .iter()
        .chain(&spares)
        .chain(&interrupts)
        .enumerate()
    {
        let at = 0x0100 + slot * 4;
        image[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    let mut restored = JupiterAceRuntime::new(Model::Ace48k, support::rom()).expect("runtime");
    restored
        .load_ace_snapshot(&encode(&image))
        .expect("snapshot is accepted");
    let machine = restored.machine_mut().expect("machine");
    support::enter(machine, "nine nine");
    support::run(machine, 20);
    let screen = support::screen(machine);
    assert!(screen.contains("nine 9 nine 9  OK"), "{screen}");
}
