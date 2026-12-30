//! Turns what the ROM's `SAVE` puts on the MIC line back into blocks.
//!
//! Pulses are decoded as they arrive and then forgotten. Only a leader starts a
//! block, so a program that drives the line to make a sound records nothing.

use serde::{Deserialize, Serialize};

// The ROM's pulses are 601 to 2,011 T-states long; see `cassette.rs`. These
// limits sit well between them.
/// A pulse shorter than this is a 0 bit.
const ONE_BIT: u32 = 1200;
/// A pulse from here up to `LONGEST` belongs to a leader.
const LEADER: u32 = 1800;
/// Nothing in a block lasts this long, so silence ends it.
const LONGEST: u32 = 3000;
/// Pulses that make a leader. The ROM's shorter one has 1,022.
const MIN_LEADER: u16 = 256;

/// One block taken from the MIC line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedBlock {
    /// The flag byte: `$00` before a header and `$FF` before data.
    pub flag: u8,
    /// Everything after the flag, parity byte included.
    pub bytes: Vec<u8>,
}

/// Where the signal has got to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Signal {
    /// Counting leader pulses.
    Leader(u16),
    /// After the first of the two sync pulses.
    Sync,
    /// In the bytes. `half` is a bit's first pulse, waiting for its second.
    Bytes {
        bytes: Vec<u8>,
        partial: u8,
        bits: u8,
        half: bool,
    },
}

/// Listens to the MIC line and keeps the blocks it hears.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TapeRecorder {
    since_edge: u32,
    signal: Signal,
    blocks: Vec<RecordedBlock>,
}

impl Default for TapeRecorder {
    fn default() -> Self {
        Self {
            since_edge: LONGEST,
            signal: Signal::Leader(0),
            blocks: Vec::new(),
        }
    }
}

impl TapeRecorder {
    /// The blocks heard so far, oldest first. An interrupted `SAVE` leaves a
    /// short one.
    #[must_use]
    pub fn blocks(&self) -> &[RecordedBlock] {
        &self.blocks
    }

    /// Counts one T-state, which ends a block when the line has gone quiet.
    pub(crate) fn tick(&mut self) {
        if self.since_edge < LONGEST {
            self.since_edge += 1;
            if self.since_edge == LONGEST {
                self.end_block();
            }
        }
    }

    /// Takes the pulse that a change of level has just finished.
    /// `tstates` calls to [`tick`](Self::tick).
    pub(crate) fn run(&mut self, tstates: u32) {
        if self.since_edge < LONGEST {
            self.since_edge = self.since_edge.saturating_add(tstates).min(LONGEST);
            if self.since_edge == LONGEST {
                self.end_block();
            }
        }
    }

    pub(crate) fn edge(&mut self) {
        let pulse = std::mem::take(&mut self.since_edge);
        match &mut self.signal {
            Signal::Leader(count) => {
                if (LEADER..LONGEST).contains(&pulse) {
                    *count = count.saturating_add(1);
                } else if *count >= MIN_LEADER && pulse < LEADER {
                    self.signal = Signal::Sync;
                } else {
                    *count = 0;
                }
            }
            Signal::Sync => {
                self.signal = Signal::Bytes {
                    bytes: Vec::new(),
                    partial: 0,
                    bits: 0,
                    half: false,
                };
            }
            Signal::Bytes { .. } if pulse >= LEADER => self.end_block(),
            Signal::Bytes {
                bytes,
                partial,
                bits,
                half,
            } => {
                *half = !*half;
                if *half {
                    return;
                }
                *partial = *partial << 1 | u8::from(pulse >= ONE_BIT);
                *bits += 1;
                if *bits == 8 {
                    bytes.push(*partial);
                    *bits = 0;
                }
            }
        }
    }

    fn end_block(&mut self) {
        let signal = std::mem::replace(&mut self.signal, Signal::Leader(0));
        if let Signal::Bytes { bytes, .. } = signal
            && let Some((&flag, bytes)) = bytes.split_first()
        {
            self.blocks.push(RecordedBlock {
                flag,
                bytes: bytes.to_vec(),
            });
        }
    }
}
