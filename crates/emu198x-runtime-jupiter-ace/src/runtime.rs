//! Runtime wrapper for the Jupiter Ace.

use emu198x_machine_jupiter_ace::{JupiterAce, TapeBlock};
use emu198x_shell::{
    AudioPacket, CapabilitySet, ControlCommand, FirmwareSet, FramePacket, HostIo, MachineCore,
    MachineError, MachineProfile, MachineTime, MediaKind, MediaSet, MediaTransportAction,
    PixelFormat, ResetKind, RunResult, StopReason,
};

use crate::input::apply_input_event;
use crate::profiles::{BIOS_FIRMWARE_ID, Model, TAPE_SLOT, profile_for};
use crate::snapshot;
use emu198x_shell::display::Display;
use format198x_jupiter_ace_tap::{Block, Header};

/// Framebuffer pixels per second.
const PIXEL_CLOCK_HZ: f64 = 6_500_000.0;

const BIOS_SIZE: usize = 8 * 1024;
/// Where a `.ace` file's settings block holds the end of the machine's RAM, at
/// `$2080`. A program can overwrite the ROM's own copy.
const RAMTOP: usize = 0x80;
/// The ROM's loop in `QUERY` that waits for a line to be entered.
const WAITING_FOR_A_KEY: std::ops::RangeInclusive<u16> = 0x059B..=0x059F;
/// Where the ROM's main loop goes on after `QUERY`. It is the only word on
/// the stack while the prompt waits.
const AFTER_QUERY: u16 = 0x04F7;
const AUDIO_SAMPLE_RATE: u32 = 48_000;

/// This machine's keyboard for the shared `press_key` / `type_string` tools:
/// the standard layout, backed by this machine's own key-name resolver so a
/// character it cannot type is refused rather than silently dropped (#1196).
/// Characters the Ace puts on a red Symbol Shift legend, paired with the
/// keycap that carries them. The modifier is Symbol Shift, not Caps Shift —
/// on this keyboard Caps Shift only selects upper case, so every punctuation
/// mark lives here. Without the table `type_string` could type letters,
/// digits and space and nothing else (#1206), which on a Forth machine means
/// it could not enter a single word definition.
///
/// Measured against the real ROM: Symbol Shift chorded with every key, the
/// echoed character read out of the Ace's character RAM. Every entry agrees
/// with MAME's `cantab/jupace.cpp` third `PORT_CHAR`.
///
/// `q`, `w` and `e` carry no red legend — the ROM falls through and returns
/// the capital letter — so they are absent here rather than mapped to
/// something they do not produce. `©` (Symbol Shift + `i`) is absent too:
/// the cell is right and MAME names the glyph, but nothing in this tree
/// verifies what the Ace's `$7F` actually draws, so it stays out until it
/// can be checked.
const SYMBOL_LEGENDS: &[(char, &str)] = &[
    ('!', "1"),
    ('@', "2"),
    ('#', "3"),
    ('$', "4"),
    ('%', "5"),
    ('&', "6"),
    ('\'', "7"),
    ('(', "8"),
    (')', "9"),
    ('_', "0"),
    ('~', "a"),
    ('*', "b"),
    ('?', "c"),
    ('\\', "d"),
    ('{', "f"),
    ('}', "g"),
    ('^', "h"),
    ('-', "j"),
    ('+', "k"),
    ('=', "l"),
    ('.', "m"),
    (',', "n"),
    (';', "o"),
    ('"', "p"),
    ('<', "r"),
    ('|', "s"),
    ('>', "t"),
    (']', "u"),
    ('/', "v"),
    ('£', "x"),
    ('[', "y"),
    (':', "z"),
];

/// This machine's keyboard for the shared `press_key` / `type_string` tools:
/// the standard layout, backed by this machine's own key-name resolver so a
/// character it cannot type is refused rather than silently dropped (#1196).
static KEYBOARD: emu198x_shell::StandardKeyboard = emu198x_shell::StandardKeyboard::with_legends(
    emu198x_shell::STANDARD_KEY_TIMING,
    crate::input::knows_key_name,
    "symbol",
    SYMBOL_LEGENDS,
)
.with_catch_up(catch_up_frames);

/// How long after `ch` the ROM next looks for a key. Forth reads the keyboard
/// only while it waits for one, so a key pressed while it runs a line is lost.
///
/// Each word is looked up through the whole dictionary, and a number only after
/// every word has failed to match. With 400 words defined, a 110-character line
/// of numbers takes up to 100 frames and a 220-character one up to 200.
fn catch_up_frames(ch: char, line_length: u32) -> u32 {
    if matches!(ch, '\n' | '\r') {
        20 + line_length + line_length / 4
    } else {
        0
    }
}

pub struct JupiterAceRuntime {
    profile: MachineProfile,
    model: Model,
    machine: Option<JupiterAce>,
    bios_bytes: Option<Vec<u8>>,
    time: MachineTime,
    rgba_framebuffer: Vec<u8>,
    rgba_width: u32,
    rgba_height: u32,
}

impl JupiterAceRuntime {
    #[must_use]
    pub fn blank(model: Model) -> Self {
        Self {
            profile: profile_for(model),
            model,
            machine: None,
            bios_bytes: None,
            time: MachineTime::default(),
            rgba_framebuffer: Vec::new(),
            rgba_width: 0,
            rgba_height: 0,
        }
    }

    /// Build directly from an 8 KB Forth ROM.
    ///
    /// # Errors
    ///
    /// Returns `MachineError::InvalidFirmware` if the ROM size is wrong.
    pub fn new(model: Model, bios: Vec<u8>) -> Result<Self, MachineError> {
        let mut runtime = Self::blank(model);
        runtime.set_bios(bios)?;
        Ok(runtime)
    }

    /// Build from a profile firmware set.
    ///
    /// # Errors
    ///
    /// Returns an error if firmware validation fails.
    pub fn from_firmware(model: Model, firmware: &FirmwareSet<'_>) -> Result<Self, MachineError> {
        let profile = profile_for(model);
        firmware.validate_for_profile(&profile)?;
        let bytes =
            firmware
                .bytes(BIOS_FIRMWARE_ID)
                .ok_or_else(|| MachineError::MissingFirmware {
                    id: BIOS_FIRMWARE_ID.to_owned(),
                })?;
        Self::new(model, bytes.to_vec())
    }

    /// Replace the ROM image and rebuild the wrapped machine.
    ///
    /// # Errors
    ///
    /// Returns `MachineError::InvalidFirmware` if the ROM size is wrong.
    pub fn set_bios(&mut self, bios: Vec<u8>) -> Result<(), MachineError> {
        if bios.len() != BIOS_SIZE {
            return Err(MachineError::InvalidFirmware {
                id: BIOS_FIRMWARE_ID.to_owned(),
                reason: format!("ROM is {} bytes; expected {BIOS_SIZE}", bios.len()),
            });
        }
        self.bios_bytes = Some(bios);
        self.rebuild_machine()
    }

    #[must_use]
    pub fn machine(&self) -> Option<&JupiterAce> {
        self.machine.as_ref()
    }

    /// Restore an ACE32 `.ace` snapshot into the live machine.
    ///
    /// The image is written from `$2000` in address order, which is what makes
    /// the container's redundancy work for us rather than against us: the file
    /// does not reproduce the Ace's address aliases, so the ACE32 configuration
    /// block it keeps at `$2000-$23FF` is overwritten when the real video RAM at
    /// `$2400` is written, the `$2800` block is overwritten by `$2C00`, and the
    /// `$3000`/`$3400`/`$3800` mirrors collapse onto `$3C00`. See
    /// the project's reference notes on the `.ace` format (unpublished).
    ///
    /// Registers are restored last, so the machine resumes where the snapshot
    /// was taken rather than restarting.
    ///
    /// # Errors
    ///
    /// Returns an error when no machine is loaded, the image is not a
    /// well-formed `.ace`, it needs more memory than the machine has, or its
    /// stack is missing from the file.
    pub fn load_ace_snapshot(&mut self, bytes: &[u8]) -> Result<(), String> {
        let snapshot = format198x_jupiter_ace_ace::Snapshot::parse(bytes)
            .map_err(|error| error.to_string())?;
        // A snapshot taken on a larger machine would have its tail silently
        // dropped by the memory map, leaving a half-loaded program that looks
        // like a bad dump. Refuse it and say which machine it wants.
        let top = snapshot.top_address();
        let fitted = match self.model.expansion_ram_kb() {
            0 => 0x3FFF,
            16 => 0x7FFF,
            _ => 0xBFFF,
        };
        if top > fitted {
            return Err(format!(
                "snapshot covers $2000-${top:04X} but this machine has RAM to ${fitted:04X}; \
                 it needs the {} KB model",
                if top > 0x7FFF { 48 } else { 16 }
            ));
        }
        let lost_word = self.lost_stack_word(&snapshot)?;
        let machine = self.machine.as_mut().ok_or("Jupiter Ace not initialised")?;
        for (offset, &byte) in snapshot.memory.iter().enumerate() {
            let addr = u16::try_from(offset)
                .ok()
                .and_then(|o| format198x_jupiter_ace_ace::LOAD_ADDRESS.checked_add(o))
                .ok_or("snapshot runs past the top of memory")?;
            machine.poke(addr, byte);
        }
        let r = snapshot.registers;
        if let Some(word) = lost_word {
            let [low, high] = word.to_le_bytes();
            machine.poke(r.sp, low);
            machine.poke(r.sp + 1, high);
        }
        let regs = &mut machine.cpu_mut().regs;
        regs.af = r.af;
        regs.bc = r.bc;
        regs.de = r.de;
        regs.hl = r.hl;
        regs.ix = r.ix;
        regs.iy = r.iy;
        regs.sp = r.sp;
        regs.pc = r.pc;
        regs.af_alt = r.af_alt;
        regs.bc_alt = r.bc_alt;
        regs.de_alt = r.de_alt;
        regs.hl_alt = r.hl_alt;
        // The interrupt state follows the register pairs in the same 32-bit
        // slots: IM, IFF1, IFF2, I and R. Without it interrupts stay off, and
        // the ROM reads the keyboard from its interrupt handler.
        let slot = |index: usize| snapshot.memory[0x0100 + index * 4];
        regs.im = slot(12);
        regs.iff1 = slot(13) != 0;
        regs.iff2 = slot(14) != 0;
        regs.i = slot(15);
        regs.r = slot(16);
        self.update_rgba_framebuffer();
        Ok(())
    }

    /// The word a snapshot's stack held above the memory in its file, if any.
    ///
    /// The stack starts at the top of RAM, but some files stop at `$7FFF`
    /// however much RAM the machine had. One saved at the prompt can still be
    /// used: its stack holds a single word, and the ROM fixes its value.
    fn lost_stack_word(
        &self,
        snapshot: &format198x_jupiter_ace_ace::Snapshot,
    ) -> Result<Option<u16>, String> {
        let r = snapshot.registers;
        if r.sp.wrapping_sub(1) <= snapshot.top_address() {
            return Ok(None);
        }
        let ramtop = u16::from_le_bytes([snapshot.memory[RAMTOP], snapshot.memory[RAMTOP + 1]]);
        let lost = ramtop.wrapping_sub(r.sp);
        if lost == 0 {
            return Ok(None);
        }
        if lost != 2 || !WAITING_FOR_A_KEY.contains(&r.pc) {
            return Err(format!(
                "the snapshot's stack is at ${:04X}, past the end of the file, \
                 so the program can't be resumed",
                r.sp
            ));
        }
        if self.model.expansion_ram_kb() < 48 {
            return Err(format!(
                "the snapshot's stack is at ${:04X}, so it needs the 48 KB model",
                r.sp
            ));
        }
        Ok(Some(AFTER_QUERY))
    }

    /// Puts a `.tap` image in the cassette deck, rewound and stopped.
    ///
    /// Blocks alternate between a header and its data, which is the only thing
    /// that tells them apart: TAP leaves out the flag byte that does it on tape.
    /// A damaged block goes on the tape as it is, for the ROM to refuse.
    ///
    /// # Errors
    ///
    /// Returns an error when no machine is loaded, or the image is not a
    /// well-formed TAP with at least one block.
    pub fn insert_tape(&mut self, bytes: &[u8]) -> Result<(), String> {
        let blocks =
            format198x_jupiter_ace_tap::decode(bytes).map_err(|error| error.to_string())?;
        if blocks.is_empty() {
            return Err("the tape image is empty".to_owned());
        }
        let machine = self.machine.as_mut().ok_or("Jupiter Ace not initialised")?;
        machine
            .cassette_mut()
            .insert(blocks.iter().enumerate().map(|(index, block)| {
                if index % 2 == 0 {
                    TapeBlock::Header(&block.bytes)
                } else {
                    TapeBlock::Data(&block.bytes)
                }
            }));
        Ok(())
    }

    /// What the ROM's `SAVE` has put on tape, as `.tap` blocks: a header and
    /// its data for each file. A file that was interrupted, or whose parity is
    /// wrong, is left out.
    fn recorded_blocks(&self) -> Vec<Block> {
        let Some(machine) = &self.machine else {
            return Vec::new();
        };
        let mut files = Vec::new();
        for pair in machine.cassette().recorder.blocks().windows(2) {
            let [header, data] = pair else { continue };
            if (header.flag, data.flag) != (0x00, 0xFF) {
                continue;
            }
            let [header, data] = [header, data].map(|block| Block {
                bytes: block.bytes.clone(),
            });
            let whole = Header::parse(&header).is_some_and(|parsed| {
                header.parity_ok()
                    && data.parity_ok()
                    && data.payload().len() == usize::from(parsed.length)
            });
            if whole {
                files.extend([header, data]);
            }
        }
        files
    }

    /// How many complete files have been saved to tape.
    #[must_use]
    pub fn recorded_files(&self) -> usize {
        self.recorded_blocks().len() / 2
    }

    /// The files saved to tape, as a `.tap` image.
    ///
    /// Saving never changes the tape in the deck. A reset keeps the recording.
    ///
    /// # Errors
    ///
    /// Returns an error when no complete file has been saved, or one is too
    /// long for the format.
    pub fn recorded_tape(&self) -> Result<Vec<u8>, String> {
        let blocks = self.recorded_blocks();
        if blocks.is_empty() {
            return Err("nothing has been saved to tape".to_owned());
        }
        format198x_jupiter_ace_tap::encode(&blocks).map_err(|error| error.to_string())
    }

    pub fn machine_mut(&mut self) -> Option<&mut JupiterAce> {
        self.machine.as_mut()
    }

    /// Install a machine restored from a snapshot, re-deriving the host RGBA
    /// framebuffer from its live state. Replaces the cold-boot rebuild on the
    /// restore path so the resumed machine keeps its CPU/RAM/display state.
    pub(crate) fn set_machine(&mut self, machine: Option<JupiterAce>) {
        if let Some(machine) = &machine {
            let width = machine.framebuffer_width();
            let height = machine.framebuffer_height();
            self.rgba_width = width;
            self.rgba_height = height;
            self.rgba_framebuffer = vec![0; (width * height * 4) as usize];
        }
        self.machine = machine;
        self.update_rgba_framebuffer();
    }

    #[must_use]
    pub fn model(&self) -> Model {
        self.model
    }

    pub(crate) fn set_time(&mut self, time: MachineTime) {
        self.time = time;
    }

    fn rebuild_machine(&mut self) -> Result<(), MachineError> {
        let Some(bios) = self.bios_bytes.clone() else {
            self.machine = None;
            return Ok(());
        };
        // A reset leaves the tape in the deck, and what has been recorded.
        let tape = self
            .machine
            .take()
            .map(|mut machine| std::mem::take(machine.cassette_mut()));
        let mut machine =
            JupiterAce::new(bios, self.model.expansion_ram_kb() * 1024).map_err(|reason| {
                MachineError::InvalidFirmware {
                    id: BIOS_FIRMWARE_ID.to_owned(),
                    reason,
                }
            })?;
        if let Some(tape) = tape {
            let deck = machine.cassette_mut();
            deck.player.load_stream(tape.player.spans().to_vec());
            deck.recorder = tape.recorder;
        }
        let width = machine.framebuffer_width();
        let height = machine.framebuffer_height();
        self.rgba_width = width;
        self.rgba_height = height;
        self.rgba_framebuffer = vec![0; (width * height * 4) as usize];
        self.machine = Some(machine);
        self.update_rgba_framebuffer();
        Ok(())
    }

    fn update_rgba_framebuffer(&mut self) {
        let Some(machine) = self.machine.as_ref() else {
            self.rgba_framebuffer.fill(0);
            return;
        };
        // ARGB words to RGBA bytes.
        let (rgba, _) = self.rgba_framebuffer.as_chunks_mut::<4>();
        for (&pixel, bytes) in machine.framebuffer().iter().zip(rgba) {
            *bytes = pixel.rotate_left(8).to_be_bytes();
        }
    }
}

impl emu198x_shell::FamilyRuntime for JupiterAceRuntime {
    type Model = Model;

    fn variant_ids() -> &'static [&'static str] {
        &Model::VARIANT_IDS
    }

    fn model_from_id(id: &str) -> Option<Model> {
        Model::from_variant_id(id)
    }

    fn variant_id(model: Model) -> &'static str {
        model.variant_id()
    }

    fn profile_for(model: Model) -> MachineProfile {
        profile_for(model)
    }

    fn known_firmware(model: Model) -> &'static [emu198x_shell::KnownFirmware] {
        crate::known_firmware::known_firmware(model)
    }

    fn rom_convention() -> emu198x_shell::RomConvention {
        emu198x_shell::RomConvention {
            env_var: Some("EMU198X_JUPITER_ACE_ROM_DIR"),
            dirs: &["jupiter-ace"],
        }
    }

    fn firmware_sources(model: Model) -> Vec<emu198x_shell::FirmwareSource> {
        model.firmware_sources()
    }

    fn from_firmware(model: Model, firmware: &FirmwareSet<'_>) -> Result<Self, MachineError> {
        Self::from_firmware(model, firmware)
    }

    fn native_frame_ticks(&self) -> u64 {
        self.model.frame_ticks()
    }
}

impl JupiterAceRuntime {
    fn run_window(
        &mut self,
        target: MachineTime,
        one_frame: bool,
        host: &mut HostIo<'_>,
    ) -> Result<RunResult, MachineError> {
        if self.machine.is_none() {
            return Ok(RunResult::new(self.time, StopReason::WaitingForInput));
        }
        for event in host.input_events {
            if let Some(machine) = self.machine.as_mut() {
                apply_input_event(machine, event);
            }
        }
        while self.time < target {
            let ticks = self
                .machine
                .as_mut()
                .expect("machine checked above")
                .run_frame();
            self.time = self.time.saturating_add(ticks);
            self.update_rgba_framebuffer();
            host.frame_sink.push_frame(FramePacket {
                signal: None,
                timestamp: self.time,
                format: PixelFormat::Rgba8888,
                width: self.rgba_width,
                height: self.rgba_height,
                palette: None,
                pixels: &self.rgba_framebuffer,
            })?;
            let audio = self
                .machine
                .as_mut()
                .expect("machine checked above")
                .take_audio_buffer();
            host.audio_sink.push_audio(AudioPacket {
                timestamp: self.time,
                sample_rate: AUDIO_SAMPLE_RATE,
                channels: 1,
                samples: &audio,
            })?;
            if one_frame {
                break;
            }
        }
        Ok(RunResult::new(self.time, StopReason::ReachedTarget))
    }
}

impl MachineCore for JupiterAceRuntime {
    fn set_machine<Q: emu198x_shell::SessionQueryProvider<Self>>(
        session: &mut emu198x_shell::HeadlessSession<Self, Q>,
        machine: &str,
    ) -> Result<emu198x_shell::VariantSwitched, emu198x_shell::LoaderError> {
        emu198x_shell::swap_variant(session, machine)
    }

    fn profile(&self) -> &MachineProfile {
        &self.profile
    }
    fn time(&self) -> MachineTime {
        self.time
    }
    fn reset(&mut self, _kind: ResetKind) {
        let _ = self.rebuild_machine();
        self.time = MachineTime::default();
    }
    fn load_media(&mut self, media: &MediaSet<'_>) -> Result<(), MachineError> {
        for image in &media.images {
            let slot = image.slot.as_ref();
            match image.kind {
                MediaKind::Snapshot if slot == "snapshot-1" => {
                    self.load_ace_snapshot(image.bytes).map_err(|reason| {
                        MachineError::InvalidMedia {
                            slot: slot.to_owned(),
                            reason,
                        }
                    })?;
                }
                MediaKind::Tape if slot == TAPE_SLOT => {
                    self.insert_tape(image.bytes)
                        .map_err(|reason| MachineError::InvalidMedia {
                            slot: slot.to_owned(),
                            reason,
                        })?;
                }
                MediaKind::Snapshot | MediaKind::Tape => {
                    return Err(MachineError::UnknownMediaSlot {
                        slot: slot.to_owned(),
                    });
                }
                kind => return Err(MachineError::UnsupportedMediaKind { kind }),
            }
        }
        Ok(())
    }
    fn run_frame(&mut self, host: &mut HostIo<'_>) -> Result<RunResult, MachineError> {
        self.run_window(MachineTime::new(u64::MAX), true, host)
    }

    fn run_until(
        &mut self,
        target: MachineTime,
        host: &mut HostIo<'_>,
    ) -> Result<RunResult, MachineError> {
        self.run_window(target, false, host)
    }

    fn export_media(&self, slot: &str, format: &str) -> Result<Vec<u8>, MachineError> {
        if slot != TAPE_SLOT {
            return Err(MachineError::UnknownMediaSlot {
                slot: slot.to_owned(),
            });
        }
        if format != "tap" {
            return Err(MachineError::UnsupportedOperation {
                operation: "export_media: the Jupiter Ace's tape exports as `tap`",
            });
        }
        self.recorded_tape()
            .map_err(|reason| MachineError::InvalidMedia {
                slot: slot.to_owned(),
                reason,
            })
    }

    fn snapshot(&self) -> Result<Vec<u8>, MachineError> {
        snapshot::encode(self)
    }
    fn restore(&mut self, bytes: &[u8]) -> Result<(), MachineError> {
        snapshot::decode(self, bytes)
    }
    fn command(&mut self, command: &ControlCommand) -> Result<(), MachineError> {
        let unsupported = MachineError::UnsupportedOperation {
            operation: command.operation_name(),
        };
        let ControlCommand::MediaTransport(transport) = command else {
            return Err(unsupported);
        };
        if transport.slot != TAPE_SLOT {
            return Err(MachineError::UnknownMediaSlot {
                slot: transport.slot.to_string(),
            });
        }
        // A blank machine has no deck, so there is nothing to start or stop.
        let Some(machine) = self.machine.as_mut() else {
            return Err(unsupported);
        };
        let player = &mut machine.cassette_mut().player;
        match transport.action {
            MediaTransportAction::Start => {
                // There is no rewind command, so Play on a finished tape
                // starts it again.
                if player.span_index() == player.span_count() {
                    player.rewind();
                }
                player.play();
            }
            MediaTransportAction::Stop => player.stop(),
            _ => return Err(unsupported),
        }
        Ok(())
    }
    /// Two pixels per 3.25 MHz T-state, and 208 T-states over 312 lines — the
    /// same raster as a ZX80, and the same 1.14.
    fn display(&self) -> Option<Display> {
        Display::television_for_region(self.profile().region, PIXEL_CLOCK_HZ, PIXEL_CLOCK_HZ)
    }

    fn capabilities(&self) -> CapabilitySet {
        self.profile.capabilities.clone()
    }
    emu198x_shell::debug_target_hooks!();
    fn keyboard_target(&self) -> Option<&dyn emu198x_shell::KeyboardTarget> {
        self.machine
            .is_some()
            .then_some(&KEYBOARD as &dyn emu198x_shell::KeyboardTarget)
    }
}

emu198x_shell::impl_z80_debug_primitives!(JupiterAceRuntime);

#[cfg(test)]
mod tests {
    use super::SYMBOL_LEGENDS;
    use crate::input::knows_key_name;

    /// A legend naming a key the layout does not have is refused rather than
    /// typed, so a typo here costs a character and reports nothing.
    #[test]
    fn every_legend_names_a_key_this_machine_has() {
        assert!(
            knows_key_name("symbol"),
            "the legend chord is Symbol Shift, so that name must resolve"
        );
        for (legend, key) in SYMBOL_LEGENDS {
            assert!(
                knows_key_name(key),
                "legend {legend:?} names {key:?}, which the layout does not have"
            );
        }
    }

    /// Two legends on one keycap would mean the second is unreachable, and
    /// two keycaps for one character means one of them is wrong.
    #[test]
    fn legends_are_one_to_one() {
        let mut chars: Vec<char> = SYMBOL_LEGENDS.iter().map(|(c, _)| *c).collect();
        chars.sort_unstable();
        let before = chars.len();
        chars.dedup();
        assert_eq!(before, chars.len(), "a character is listed twice");

        let mut keys: Vec<&str> = SYMBOL_LEGENDS.iter().map(|(_, k)| *k).collect();
        keys.sort_unstable();
        let before = keys.len();
        keys.dedup();
        assert_eq!(before, keys.len(), "a keycap carries two legends");
    }

    /// This is a Forth machine, so punctuation is not decoration: without
    /// these the Ace cannot be given a word definition, a stack operator or
    /// a print. `.` and `+` alone are the difference between `2 3 + .` and
    /// nothing at all.
    #[test]
    fn the_forth_punctuation_is_reachable() {
        for ch in ['.', '+', '-', '*', '/', ';', ':', '"', '<', '>', '=', ','] {
            assert!(
                SYMBOL_LEGENDS.iter().any(|(c, _)| *c == ch),
                "{ch:?} is still unreachable, so Forth cannot be typed"
            );
        }
    }

    /// `q`, `w` and `e` carry no red legend — the ROM falls through to the
    /// capital letter. Listing them would map a character onto a chord that
    /// does not produce it.
    #[test]
    fn keys_without_a_red_legend_are_not_listed() {
        for key in ["q", "w", "e"] {
            assert!(
                !SYMBOL_LEGENDS.iter().any(|(_, k)| *k == key),
                "{key:?} is listed as carrying a symbol legend, but it does not"
            );
        }
    }
}

#[cfg(test)]
mod typing_tests {
    use super::KEYBOARD;
    use emu198x_shell::KeyboardTarget;

    /// The times come from the real ROM; `tests/typed_program.rs` checks them.
    #[test]
    fn typed_text_waits_for_the_rom() {
        assert_eq!(KEYBOARD.catch_up_frames('A', 200), 0);
        assert!(KEYBOARD.catch_up_frames('\n', 0) >= 20);
        assert!(KEYBOARD.catch_up_frames('\n', 220) >= 200);
    }
}
