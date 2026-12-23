//! Driving the real Forth ROM from a test.

use emu198x_machine_jupiter_ace::{JupiterAce, JupiterAceKey as Key};
use emu198x_zilog_z80::Z80Stepper;
use std::path::PathBuf;

pub fn rom() -> Vec<u8> {
    let path = std::env::var_os("EMU198X_JUPITER_ACE_ROM").map_or_else(
        || {
            PathBuf::from(std::env::var_os("HOME").expect("HOME"))
                .join(".emu198x/roms/jupiter-ace/ace.rom")
        },
        PathBuf::from,
    );
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!("Jupiter Ace ROM at {}: {error}", path.display());
    })
}

/// A machine at the Forth prompt.
pub fn booted(expansion_ram: usize) -> JupiterAce {
    let mut ace = JupiterAce::new(rom(), expansion_ram).expect("8 KB ROM");
    run(&mut ace, 100);
    ace
}

pub fn run(ace: &mut JupiterAce, frames: u32) {
    for _ in 0..frames {
        ace.run_frame();
    }
}

fn keys(ch: char) -> (Key, bool) {
    use Key::*;
    let key = match ch {
        'a' => A,
        'b' => B,
        'c' => C,
        'd' => D,
        'e' => E,
        'f' => F,
        'g' => G,
        'h' => H,
        'i' => I,
        'j' => J,
        'k' => K,
        'l' => L,
        'm' => M,
        'n' => N,
        'o' => O,
        'p' => P,
        'q' => Q,
        'r' => R,
        's' => S,
        't' => T,
        'u' => U,
        'v' => V,
        'w' => W,
        'x' => X,
        'y' => Y,
        'z' => Z,
        '0' => N0,
        '1' => N1,
        '2' => N2,
        '3' => N3,
        '4' => N4,
        '5' => N5,
        '6' => N6,
        '7' => N7,
        '8' => N8,
        '9' => N9,
        ' ' => Space,
        ':' => return (Z, true),
        ';' => return (O, true),
        '.' => return (M, true),
        _ => panic!("no key for {ch:?}"),
    };
    (key, false)
}

/// Types a line and presses ENTER, leaving the machine a few frames later.
pub fn enter(ace: &mut JupiterAce, line: &str) {
    type_line(ace, line);
    run(ace, 3);
    ace.release_all_keys();
}

/// Types a line and leaves ENTER held down.
fn type_line(ace: &mut JupiterAce, line: &str) {
    for ch in line.chars() {
        let (key, symbol) = keys(ch);
        if symbol {
            ace.press_key(Key::SymbolShift);
            run(ace, 2);
        }
        ace.press_key(key);
        run(ace, 4);
        ace.release_all_keys();
        run(ace, 4);
    }
    ace.press_key(Key::Enter);
}

/// The screen's 24 rows as text.
pub fn screen(ace: &JupiterAce) -> String {
    (0..24u16)
        .map(|row| {
            let line: String = (0..32u16)
                .map(|col| match ace.peek(0x2400 + row * 32 + col) & 0x7f {
                    code @ 0x20..=0x7e => char::from(code),
                    _ => ' ',
                })
                .collect();
            format!("{}\n", line.trim_end())
        })
        .collect()
}

/// Enters a line and returns the lengths between MIC edges from then on.
#[allow(dead_code)] // each test binary uses its own part of this module
pub fn mic_pulses(ace: &mut JupiterAce, line: &str, tstates: u64) -> Vec<u32> {
    type_line(ace, line);
    let (mut level, mut last, mut pulses) = (ace.cassette().mic_level(), None, Vec::new());
    for now in 0..tstates {
        if now == 200_000 {
            ace.release_all_keys();
        }
        ace.step_tick();
        if ace.cassette().mic_level() != level {
            level = !level;
            if let Some(last) = last.replace(now) {
                pulses.push(u32::try_from(now - last).expect("short pulse"));
            }
        }
    }
    pulses
}
