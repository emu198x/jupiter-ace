//! The cassette port: the EAR input, the MIC output and a tape deck.
//!
//! Every fact here is read from the Ace's own ROM (Jupiter Cantab, 1982):
//!
//! - **EAR is data bit 5.** The edge detector at `$1911` reads port `$7FFE`,
//!   rotates the byte right once and tests bit 4.
//! - **MIC is data bit 3.** The save routine at `$1820` writes `$00` and `$08`
//!   in turn.
//!
//! The ROM looks for edges, never for a level, so the polarity of either line
//! has no effect on a load. An idle EAR line reads 1 here, which is not
//! established for the hardware.

use emu198x_tape_playback::{TapePlayer, TapeSpan, data_block_spans, push_pulse};
use serde::{Deserialize, Serialize};

use crate::TapeRecorder;

// The ROM writes 8,192 levels for a header's leader and 1,024 for data's, but
// the first of each repeats the level already on the line and makes no edge.
/// Leader pulses before a header, counting the one from the line at rest.
const HEADER_LEADER: usize = 8191;
/// Leader pulses before data, after the gap.
const DATA_LEADER: usize = 1022;

// Pulse lengths in T-states, timed between MIC edges while the ROM saved.
// Successive halves of a bit differ by one T-state; these are the shorter.
const LEADER_PULSE: u32 = 2011;
const SYNC_PULSES: [u32; 2] = [601, 791];
const ZERO_PULSE: u32 = 801;
const ONE_PULSE: u32 = 1591;
/// The pulse that closes a block.
const END_PULSE: u32 = 917;
/// From the end of a header to the first edge of its data's leader.
const HEADER_GAP: u32 = 6014;
/// Silence after a file: one second. A real tape has whatever the user left.
const FILE_GAP: u32 = 3_250_000;

/// One block as the ROM saves it, parity byte included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapeBlock<'a> {
    /// A file's header, sent after flag byte `$00`.
    Header(&'a [u8]),
    /// A file's contents, sent after flag byte `$FF`.
    Data(&'a [u8]),
}

impl TapeBlock<'_> {
    fn push_spans(self, level: &mut bool, spans: &mut Vec<TapeSpan>) {
        let (flag, leader, gap, bytes) = match self {
            Self::Header(bytes) => (0x00, HEADER_LEADER, HEADER_GAP, bytes),
            Self::Data(bytes) => (0xFF, DATA_LEADER, FILE_GAP, bytes),
        };
        for _ in 0..leader {
            push_pulse(level, LEADER_PULSE, spans);
        }
        for pulse in SYNC_PULSES {
            push_pulse(level, pulse, spans);
        }
        data_block_spans(&[flag], 8, ZERO_PULSE, ONE_PULSE, level, spans);
        data_block_spans(bytes, 8, ZERO_PULSE, ONE_PULSE, level, spans);
        push_pulse(level, END_PULSE, spans);
        push_pulse(level, gap, spans);
    }
}

/// The tape deck and the two cassette lines.
///
/// Serialisable, so a saved state can resume in the middle of a load. It is
/// kept out of [`JupiterAce`](crate::JupiterAce)'s own serialised form, which
/// older saved states already use.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cassette {
    /// The deck. Its clock is the CPU's, in T-states.
    pub player: TapePlayer,
    mic: bool,
    /// Not part of this struct's saved form, so states from before there was a
    /// recorder still load. A host saves it separately.
    #[serde(skip)]
    pub recorder: TapeRecorder,
}

impl Cassette {
    /// Puts a tape in the deck, rewound and stopped, with the signal the ROM's
    /// own `SAVE` would have recorded.
    pub fn insert<'a>(&mut self, blocks: impl IntoIterator<Item = TapeBlock<'a>>) {
        let (mut level, mut spans) = (false, Vec::new());
        for block in blocks {
            block.push_spans(&mut level, &mut spans);
        }
        self.player.load_stream(spans);
    }

    /// Whether the last `OUT` to an even port left the MIC line high.
    #[must_use]
    pub const fn mic_level(&self) -> bool {
        self.mic
    }

    /// Runs the deck for one T-state.
    pub(crate) fn tick(&mut self) {
        self.player.advance_tstates(1);
        self.recorder.tick();
    }

    /// `tstates` calls to [`tick`](Self::tick).
    pub(crate) fn run(&mut self, tstates: u32) {
        self.player.advance_tstates(tstates);
        self.recorder.run(tstates);
    }

    pub(crate) fn latch_mic(&mut self, value: u8) {
        let level = value & 0x08 != 0;
        if level != self.mic {
            self.mic = level;
            self.recorder.edge();
        }
    }

    /// Bit 5 of an even-port read.
    pub(crate) fn ear_bit(&self) -> u8 {
        u8::from(!self.player.ear_level()) << 5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_the_roms_leaders_flags_and_gap() {
        let mut deck = Cassette::default();
        deck.insert([TapeBlock::Header(&[0x80]), TapeBlock::Data(&[0x01])]);
        let pulses: Vec<u32> = deck
            .player
            .spans()
            .iter()
            .map(|span| match span {
                TapeSpan::Pulse(length) => *length,
                other => panic!("not a pulse: {other:?}"),
            })
            .collect();
        let (header, data) = pulses.split_at(8191 + 2 + 32 + 2);
        assert!(header[..8191].iter().all(|&pulse| pulse == 2011));
        assert_eq!(header[8191..8193], [601, 791]);
        assert_eq!(header[8193..8209], [801; 16], "flag $00");
        assert_eq!(header[8209..8211], [1591; 2], "most significant bit first");
        assert_eq!(header[8211..8225], [801; 14]);
        assert_eq!(header[8225..], [917, 6014]);
        assert!(data[..1022].iter().all(|&pulse| pulse == 2011));
        assert_eq!(data[1024..1040], [1591; 16], "flag $FF");
        assert_eq!(data.len(), 1022 + 2 + 32 + 2);
    }

    /// Plays a tape from one deck into another's MIC line.
    fn record(blocks: &[TapeBlock<'_>], stop_after: usize) -> Cassette {
        let (mut from, mut to) = (Cassette::default(), Cassette::default());
        from.insert(blocks.iter().copied());
        from.player.play();
        while from.player.is_playing() && from.player.span_index() < stop_after {
            from.tick();
            to.tick();
            to.latch_mic(u8::from(from.player.ear_level()) << 3);
        }
        for _ in 0..FILE_GAP {
            to.tick();
        }
        to
    }

    #[test]
    fn a_recording_holds_the_blocks_that_were_played() {
        let every_byte: Vec<u8> = (0..=255).collect();
        let deck = record(
            &[
                TapeBlock::Header(&[1, 2]),
                TapeBlock::Data(&every_byte),
                TapeBlock::Header(&[3]),
                TapeBlock::Data(&[4]),
            ],
            usize::MAX,
        );
        let blocks: Vec<(u8, &[u8])> = deck
            .recorder
            .blocks()
            .iter()
            .map(|block| (block.flag, &block.bytes[..]))
            .collect();
        assert_eq!(
            blocks,
            [
                (0x00, &[1, 2][..]),
                (0xFF, &every_byte[..]),
                (0x00, &[3][..]),
                (0xFF, &[4][..]),
            ]
        );
    }

    #[test]
    fn an_interrupted_block_ends_at_its_last_whole_byte() {
        // Leader, sync, flag, one byte and half of the next.
        let deck = record(&[TapeBlock::Header(&[7, 8])], 8191 + 2 + 16 + 16 + 8);
        assert_eq!(deck.recorder.blocks()[0].bytes, [7]);
    }

    #[test]
    fn a_tone_is_not_a_recording() {
        let mut deck = Cassette::default();
        for index in 0..10_000_u32 {
            for _ in 0..1000 {
                deck.tick();
            }
            deck.latch_mic(u8::from(index % 2 == 0) << 3);
        }
        assert!(deck.recorder.blocks().is_empty());
    }
}
