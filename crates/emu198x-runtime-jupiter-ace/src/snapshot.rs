//! Postcard-encoded snapshot envelope for the Jupiter Ace runtime.
//!
//! Serialises the **live machine** (CPU, RAM, video/char RAM, display, and
//! keyboard) so a restore resumes exactly where it left off, rather than the
//! old bootstrap envelope that cold-booted from the ROM. Mirrors the Game Boy /
//! NES snapshot shape: a borrowing envelope for encode (no clone), an owning
//! envelope for decode.

use emu198x_machine_jupiter_ace::{Cassette, JupiterAce, TapeRecorder};
use emu198x_shell::{MachineCore, MachineError, MachineTime};
use serde::{Deserialize, Serialize};

use crate::runtime::JupiterAceRuntime;

/// Version 5 added the cassette after everything version 4 holds, and version 6
/// adds what has been saved to tape after that.
const SNAPSHOT_VERSION: u16 = 6;
/// The oldest version that still loads. What it lacks comes back empty.
const OLDEST_VERSION: u16 = 4;

/// Borrowing envelope used during encode — avoids cloning the live machine.
#[derive(Serialize)]
struct AceRuntimeSnapshotRef<'a> {
    version: u16,
    time: u64,
    model_id: &'a str,
    machine: Option<&'a JupiterAce>,
    cassette: Option<&'a Cassette>,
    recorder: Option<&'a TapeRecorder>,
}

/// Owning envelope used during decode: the part every version shares.
#[derive(Deserialize)]
struct AceRuntimeSnapshotV4 {
    version: u16,
    time: u64,
    model_id: String,
    machine: Option<JupiterAce>,
}

pub(crate) fn encode(runtime: &JupiterAceRuntime) -> Result<Vec<u8>, MachineError> {
    let snapshot = AceRuntimeSnapshotRef {
        version: SNAPSHOT_VERSION,
        time: runtime.time().get(),
        model_id: runtime.model().model_id(),
        machine: runtime.machine(),
        cassette: runtime.machine().map(JupiterAce::cassette),
        recorder: runtime.machine().map(|ace| &ace.cassette().recorder),
    };
    postcard::to_allocvec(&snapshot).map_err(|reason| MachineError::InvalidSnapshot {
        reason: format!("encode failed: {reason}"),
    })
}

pub(crate) fn decode(runtime: &mut JupiterAceRuntime, bytes: &[u8]) -> Result<(), MachineError> {
    let (version, _) = postcard::take_from_bytes::<u16>(bytes).map_err(|reason| {
        MachineError::InvalidSnapshot {
            reason: format!("decode failed: {reason}"),
        }
    })?;
    if !(OLDEST_VERSION..=SNAPSHOT_VERSION).contains(&version) {
        return Err(MachineError::InvalidSnapshot {
            reason: format!(
                "unsupported snapshot version {version}; expected {OLDEST_VERSION} to {SNAPSHOT_VERSION}"
            ),
        });
    }
    let invalid = |reason| MachineError::InvalidSnapshot {
        reason: format!("decode failed: {reason}"),
    };
    let (snapshot, rest) =
        postcard::take_from_bytes::<AceRuntimeSnapshotV4>(bytes).map_err(invalid)?;
    debug_assert_eq!(snapshot.version, version);
    let (mut cassette, rest) = if version >= 5 {
        postcard::take_from_bytes::<Option<Cassette>>(rest).map_err(invalid)?
    } else {
        (None, rest)
    };
    if version >= 6
        && let Some(cassette) = &mut cassette
    {
        cassette.recorder = postcard::from_bytes::<Option<TapeRecorder>>(rest)
            .map_err(invalid)?
            .unwrap_or_default();
    }
    if snapshot.model_id != runtime.model().model_id() {
        return Err(MachineError::InvalidSnapshot {
            reason: format!(
                "snapshot model {} does not match runtime model {}",
                snapshot.model_id,
                runtime.model().model_id()
            ),
        });
    }
    runtime.set_time(MachineTime::new(snapshot.time));
    let mut machine = snapshot.machine;
    if let Some(machine) = &mut machine {
        machine.cpu_mut().rehydrate_walker_sequence();
        *machine.cassette_mut() = cassette.unwrap_or_default();
    }
    runtime.set_machine(machine);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{AceRuntimeSnapshotRef, OLDEST_VERSION, SNAPSHOT_VERSION, decode, encode};
    use crate::profiles::Model;
    use crate::runtime::JupiterAceRuntime;
    use emu198x_machine_jupiter_ace::JupiterAce;
    use emu198x_shell::MachineError;

    #[test]
    fn decode_rejects_future_version_before_payload_decode() {
        let mut runtime = JupiterAceRuntime::blank(Model::Ace3k);
        let future_version = SNAPSHOT_VERSION + 1;
        let bytes = postcard::to_allocvec(&future_version).expect("future version should encode");

        let err = decode(&mut runtime, &bytes).expect_err("future version should reject");
        match err {
            MachineError::InvalidSnapshot { reason } => {
                assert!(
                    reason.contains(&format!("unsupported snapshot version {future_version}")),
                    "unexpected reason: {reason}"
                );
            }
            other => panic!("expected InvalidSnapshot, got {other:?}"),
        }
    }

    /// Version 5 ends where the recording starts.
    #[test]
    fn version_5_keeps_its_tape() {
        let mut saved = JupiterAceRuntime::new(Model::Ace3k, vec![0; 0x2000]).expect("runtime");
        saved.insert_tape(&[1, 0, 0]).expect("a one-byte block");
        let mut version_5 = postcard::to_allocvec(&AceRuntimeSnapshotRef {
            version: 5,
            time: 7,
            model_id: saved.model().model_id(),
            machine: saved.machine(),
            cassette: saved.machine().map(JupiterAce::cassette),
            recorder: None,
        })
        .expect("encodes");
        version_5.pop(); // the absent recording is one byte

        let mut runtime = JupiterAceRuntime::new(Model::Ace3k, vec![0; 0x2000]).expect("runtime");
        decode(&mut runtime, &version_5).expect("version 5 loads");
        assert_eq!(
            runtime.machine().map(JupiterAce::cassette),
            saved.machine().map(JupiterAce::cassette)
        );
    }

    /// Version 4 ends where the cassette starts. It loads with an empty deck,
    /// even over a machine that had a tape in.
    #[test]
    fn version_4_loads_with_an_empty_deck() {
        let mut saved = JupiterAceRuntime::new(Model::Ace3k, vec![0; 0x2000]).expect("runtime");
        saved.machine_mut().expect("machine").poke(0x3C00, 0xA5);
        let mut version_4 = postcard::to_allocvec(&AceRuntimeSnapshotRef {
            version: OLDEST_VERSION,
            time: 7,
            model_id: saved.model().model_id(),
            machine: saved.machine(),
            cassette: None,
            recorder: None,
        })
        .expect("encodes");
        // The absent cassette and recording are one byte each.
        version_4.truncate(version_4.len() - 2);

        let mut runtime = JupiterAceRuntime::new(Model::Ace3k, vec![0; 0x2000]).expect("runtime");
        runtime.insert_tape(&[1, 0, 0]).expect("a one-byte block");
        decode(&mut runtime, &version_4).expect("version 4 loads");
        let machine = runtime.machine().expect("machine");
        assert_eq!(machine.peek(0x3C00), 0xA5);
        assert!(!machine.cassette().player.has_tape());
        assert!(encode(&runtime).is_ok());
    }

    /// Version 2 cannot preserve the accepted Z80 interrupt sequence identity.
    #[test]
    fn decode_rejects_version_2_before_payload_decode() {
        let mut runtime = JupiterAceRuntime::blank(Model::Ace3k);
        let bytes = postcard::to_allocvec(&2_u16).expect("legacy version should encode");

        let err = decode(&mut runtime, &bytes).expect_err("version 2 should reject");
        match err {
            MachineError::InvalidSnapshot { reason } => {
                assert!(
                    reason.contains("unsupported snapshot version 2"),
                    "unexpected reason: {reason}"
                );
            }
            other => panic!("expected InvalidSnapshot, got {other:?}"),
        }
    }

    /// Version 3 has no partial-window beeper integration state, so accepting
    /// it would introduce an audio discontinuity at the restore boundary.
    #[test]
    fn decode_rejects_version_3_before_payload_decode() {
        let mut runtime = JupiterAceRuntime::blank(Model::Ace3k);
        let bytes = postcard::to_allocvec(&3_u16).expect("legacy version should encode");

        let err = decode(&mut runtime, &bytes).expect_err("version 3 should reject");
        match err {
            MachineError::InvalidSnapshot { reason } => {
                assert!(
                    reason.contains("unsupported snapshot version 3"),
                    "unexpected reason: {reason}"
                );
            }
            other => panic!("expected InvalidSnapshot, got {other:?}"),
        }
    }
}
