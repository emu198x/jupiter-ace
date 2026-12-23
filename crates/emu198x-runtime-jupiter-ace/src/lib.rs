//! Jupiter Ace family metadata and runtime surface.

mod input;
mod known_firmware;
mod profiles;
mod queries;
mod runtime;
mod snapshot;

pub use profiles::{BIOS_FIRMWARE_ID, Model, TAPE_SLOT, profile_for, profiles};
pub use queries::JupiterAceSessionQueryProvider;
pub use runtime::JupiterAceRuntime;
