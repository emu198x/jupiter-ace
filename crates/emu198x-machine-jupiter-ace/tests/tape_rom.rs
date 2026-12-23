//! The cassette port against the Ace's own ROM.

mod support;

use emu198x_machine_jupiter_ace::{JupiterAce, TapeBlock};
use emu198x_tape_playback::TapeSpan;
use support::{booted, enter, mic_pulses, run, screen};

const SECOND: u64 = 3_250_000;

/// What `SAVE` puts on the MIC line is what the deck plays for the same bytes.
#[test]
#[ignore = "FIXTURE: needs an 8 KB Jupiter Ace Forth ROM — run with --ignored"]
fn the_deck_plays_the_signal_the_rom_saves() {
    let mut ace = booted(0);
    enter(&mut ace, "create zip");
    run(&mut ace, 5);
    let saved = mic_pulses(&mut ace, "save tape", 9 * SECOND);

    ace.cassette_mut().insert([
        TapeBlock::Header(&[
            0x00, 0x74, 0x61, 0x70, 0x65, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20, 0x0a, 0x00, 0x51,
            0x3c, 0x58, 0x3c, 0x4c, 0x3c, 0x4c, 0x3c, 0x4f, 0x3c, 0x5b, 0x3c, 0x17,
        ]),
        TapeBlock::Data(&[
            0x5a, 0x49, 0xd0, 0x07, 0x00, 0x49, 0x3c, 0x03, 0xec, 0x0f, 0x51,
        ]),
    ]);
    let spans = ace.cassette().player.spans();
    // The deck starts from a line at rest and ends with the silence after the
    // file. Neither lies between two MIC edges.
    let played = &spans[1..spans.len() - 1];
    assert_eq!(saved.len(), played.len());
    for (index, (saved, played)) in saved.iter().zip(played).enumerate() {
        let TapeSpan::Pulse(played) = played else {
            panic!("span {index} is {played:?}");
        };
        // Bits alternate by one T-state, and the first bit after the sync and
        // after each byte is reached by a different path through the ROM.
        assert!(
            saved.abs_diff(*played) <= 4,
            "pulse {index}: the ROM saved {saved}, the deck plays {played}"
        );
    }
}

/// Saves a word on one machine and loads it on another.
#[test]
#[ignore = "FIXTURE: needs an 8 KB Jupiter Ace Forth ROM — run with --ignored"]
fn a_saved_word_loads_and_runs_on_another_machine() {
    let mut saver = booted(0);
    enter(&mut saver, ": zip 6 7 0 0 . . . . ;");
    run(&mut saver, 5);
    let pulses = mic_pulses(&mut saver, "save tape", 9 * SECOND);

    let mut loader: JupiterAce = booted(0);
    loader.cassette_mut().player.load_pulses(pulses);
    enter(&mut loader, "load tape");
    loader.cassette_mut().player.play();
    run(&mut loader, 9 * 50);
    enter(&mut loader, "zip");
    run(&mut loader, 10);
    let screen = screen(&loader);
    assert!(screen.contains("Dict: tape"), "{screen}");
    assert!(screen.contains("0 0 7 6"), "{screen}");
}
