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

    pub(crate) fn latch_mic(&mut self, value: u8) {
        self.mic = value & 0x08 != 0;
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
}
