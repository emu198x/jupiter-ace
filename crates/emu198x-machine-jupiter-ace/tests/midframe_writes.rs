//! A write to display RAM changes only the characters fetched after it.

use emu198x_machine_jupiter_ace::{FB_HEIGHT, FB_WIDTH, JupiterAce, TSTATES_PER_FRAME};
use emu198x_z80_cadence::Z80Machine;

const LIT: u32 = 0xFFCF_CFCF;
const DARK: u32 = 0xFF00_0000;
/// Lines from the interrupt to the picture, and T-states in a line.
const FIRST_LINE: u64 = 64;
const LINE: u64 = 208;

/// A halted machine with character 1 in every cell, its patterns all lit.
fn lit_screen() -> JupiterAce {
    let mut ace = JupiterAce::new(vec![0x76; 8192], 0).expect("an 8 KB ROM");
    for cell in 0..768 {
        ace.poke(0x2400 + cell, 1);
    }
    for row in 0..8 {
        ace.poke(0x2C08 + row, 0xFF);
    }
    ace.run_frame();
    ace
}

fn dot(ace: &JupiterAce, x: u32, y: u32) -> u32 {
    let (left, top) = ((FB_WIDTH - 256) / 2, (FB_HEIGHT - 192) / 2);
    ace.framebuffer()[((top + y) * FB_WIDTH + left + x) as usize]
}

/// Advance `tstates` into a frame, make `write`, and finish the frame.
fn write_at(tstates: u64, write: impl Fn(&mut JupiterAce)) -> JupiterAce {
    let mut ace = lit_screen();
    ace.advance_tstates(tstates);
    write(&mut ace);
    ace.advance_tstates(u64::from(TSTATES_PER_FRAME) - tstates);
    ace
}

#[test]
fn a_character_set_write_leaves_earlier_rows_alone() {
    let ace = write_at(u64::from(TSTATES_PER_FRAME) / 2, |ace| {
        for row in 0..8 {
            ace.poke(0x2C08 + row, 0);
        }
    });
    assert_eq!(dot(&ace, 0, 0), LIT);
    assert_eq!(dot(&ace, 255, 191), DARK);
}

#[test]
fn a_write_between_two_fetches_changes_only_the_second() {
    // Picture line 10 is pattern row 2 of character row 1. Column 5 is loaded
    // as its cell ends, 6 * 4 T-states into the line.
    let after_column_5 = (FIRST_LINE + 10) * LINE + 6 * 4;
    let ace = write_at(after_column_5, |ace| ace.poke(0x2C08 + 2, 0));
    assert_eq!(dot(&ace, 5 * 8 + 7, 10), LIT, "column 5 was already loaded");
    assert_eq!(dot(&ace, 6 * 8, 10), DARK, "column 6 was not");

    let ace = write_at(after_column_5 - 1, |ace| ace.poke(0x2C08 + 2, 0));
    assert_eq!(dot(&ace, 4 * 8 + 7, 10), LIT);
    assert_eq!(
        dot(&ace, 5 * 8, 10),
        DARK,
        "one T-state earlier reaches column 5"
    );
}

#[test]
fn a_screen_write_takes_effect_from_the_next_line_of_its_cell() {
    // Character 0 has a blank pattern. Replace row 0, column 0 after its
    // fourth line has been fetched.
    let ace = write_at((FIRST_LINE + 3) * LINE + 4, |ace| ace.poke(0x2400, 0));
    assert_eq!(dot(&ace, 0, 3), LIT);
    assert_eq!(dot(&ace, 0, 4), DARK);
    assert_eq!(dot(&ace, 8, 4), LIT, "the next column is untouched");
}
