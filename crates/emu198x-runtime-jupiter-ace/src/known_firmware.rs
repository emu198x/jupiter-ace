//! The published dumps of the Jupiter Ace firmware, by chip, size and SHA-1.
//!
//! The names and checksums are those of MAME's ROM set `jupace`.
//! `emu198x-shell` finds a chip by them whatever its file is called, on its own
//! or in a set's zip.

use emu198x_shell::{DumpPart, KnownFirmware};

use crate::profiles::{BIOS_FIRMWARE_ID, Model};

/// The Forth ROM is in two 4 KiB chips.
const KNOWN: &[KnownFirmware] = &[KnownFirmware::new(
    BIOS_FIRMWARE_ID,
    &[
        DumpPart::whole(
            "rom-a.z1",
            0x1000,
            "8fa97eb71e5dd17c7d190c6587ee3840f839347c",
        ),
        DumpPart::whole(
            "rom-b.z2",
            0x1000,
            "98c5d4bcd74bcf014268cf4c00b2007ea5cc21f3",
        ),
    ],
)];

pub(crate) const fn known_firmware(model: Model) -> &'static [KnownFirmware] {
    match model {
        Model::Ace3k | Model::Ace16k | Model::Ace48k => KNOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_dump_is_for_an_image_its_model_takes() {
        for model in Model::ALL {
            let sources = model.firmware_sources();
            for entry in known_firmware(model) {
                assert!(
                    sources.iter().any(|source| source.id == entry.id),
                    "{model:?}: {}",
                    entry.id
                );
                assert_eq!(entry.image_size(), 0x2000, "{model:?}: {}", entry.id);
                for part in entry.parts {
                    assert!(part.offset + part.length <= part.size, "{}", part.chip);
                    assert_eq!(part.sha1.len(), 40, "{}", part.chip);
                }
            }
        }
    }
}
