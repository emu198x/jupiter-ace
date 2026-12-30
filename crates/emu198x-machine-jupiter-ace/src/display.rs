//! Jupiter Ace character-based display.
//!
//! The Ace has a 32×24 character display. Each character position reads a
//! character code from video RAM ($2000-$23FF) and looks up the 8×8 pixel
//! pattern from character RAM ($2C00-$2FFF). The first 128 entries are
//! user-definable; codes 128-255 display the inverse of code 0-127.
//!
//! The display is monochrome: normal characters are white on black; bit 7 inverts them.
//! Jupiter Cantab, User's Manual (1982), chapter 12; MAME cantab/jupace.cpp
//! screen_update emits glyph bits directly into its 0-black/1-white palette.
//!
//! # Why inline (not a chip crate)
//!
//! There is no dedicated video IC on the Jupiter Ace board — the display
//! is the Z80 + DRAM rendering scanout from RAM-resident character data
//! at frame rate. There is no separate silicon to wrap, and no other
//! workspace consumer would reuse this rendering loop (no other Ace-
//! family machine exists), so this stays inline as part of the
//! machine itself. Contrast with the VIC-20's MOS 6560/6561 (real IC,
//! extracted to `emu198x-mos-vic-i`) or the Atom's MC6847 (real IC, shared via
//! `emu198x-motorola-vdg-6847`).
//!
//! # Timing
//!
//! The Ace uses a PAL display: 312 lines, 208 T-states per line = 64,896
//! T-states per frame at 3.25 MHz (~50.3 Hz). The active display area is
//! 256×192 pixels (32×24 characters × 8×8 pixels), surrounded by a
//! 32 / 24 px border to match the wider TV-visible envelope.
//!
//! Each character row is fetched as the beam reaches it, so a write to video
//! or character RAM changes only what is fetched afterwards. See
//! [`FIRST_ACTIVE_LINE`] and [`Display::fetch`].

/// Active display area: 32 x 24 characters @ 8 x 8 px.
pub const ACTIVE_WIDTH: u32 = 256;
pub const ACTIVE_HEIGHT: u32 = 192;

/// Border thickness around the active area.
///
/// Vertically this is what a PAL field has left over around the 192 active
/// lines: 288 less 192, halved. It is not a chosen figure, and it is not the
/// ZX81's — this used to copy the ZX81 ULA's 24, which #1053 then corrected
/// upstream to the set's own field without this machine following. 24 left
/// the Ace showing 240 lines of a 288-line field, which the #1054 audit read
/// as 83%.
///
/// Horizontally it stays at 32, giving a 320-pixel frame against a set's window
/// of 338 — **a little narrower**, which the #1054 audit reads as 95%. That
/// cannot be derived: `FIRST_CHAR_TSTATE`-style horizontal anchors are fitted
/// constants on this family, so deriving a width from one would be circular.
/// The ZX80 and ZX81 keep their 320 for the same reason, and closing the gap
/// on all three needs one measurement against a reference. See
/// <https://github.com/emu198x/emu198x/blob/main/decisions/the-framebuffer-is-the-sets-window.md>.
pub const BORDER_LEFT: u32 = 32;
pub const BORDER_RIGHT: u32 = 32;
pub const BORDER_TOP: u32 = (PAL_ACTIVE_LINES - ACTIVE_HEIGHT) / 2;
pub const BORDER_BOTTOM: u32 = PAL_ACTIVE_LINES - ACTIVE_HEIGHT - BORDER_TOP;

/// Scan lines a PAL set displays, and so the height of the framebuffer.
///
/// The Ace is PAL only — its profile states `Region::Pal` and its frame is
/// 312 lines at 208 T-states — so this is a constant here rather than a
/// region parameter like GTIA's or the VDP's.
pub const PAL_ACTIVE_LINES: u32 = 288;

/// Framebuffer dimensions (active + border).
pub const FB_WIDTH: u32 = ACTIVE_WIDTH + BORDER_LEFT + BORDER_RIGHT;
pub const FB_HEIGHT: u32 = ACTIVE_HEIGHT + BORDER_TOP + BORDER_BOTTOM;

/// Characters per row.
const CHARS_PER_ROW: usize = 32;
/// Character rows.
const CHAR_ROWS: usize = 24;
/// Pixels per character (width and height).
const CHAR_SIZE: usize = 8;

/// Video RAM size: 32x24 = 768 bytes. Public documented constant —
/// kept so call sites that want to allocate a Jupiter Ace-shaped
/// video buffer can avoid hard-coding the product.
#[allow(dead_code)]
pub const VIDEO_RAM_SIZE: usize = CHARS_PER_ROW * CHAR_ROWS;
/// Character RAM size: 128 characters x 8 bytes = 1024 bytes. Same
/// rationale as `VIDEO_RAM_SIZE`.
#[allow(dead_code)]
pub const CHAR_RAM_SIZE: usize = 1024;

/// T-states per scanline, from the video counter chain on the circuit diagram
/// (*The Computer Journal* #70).
///
/// The 6.5 MHz crystal feeds Z9 (LS393): its first half free-runs as a divide
/// by 16, its second half takes `E` and emits `F` at divide by 32 overall.
/// `F` clocks Z10's first half, which a 3-input AND on `G`,`I`,`J` clears at
/// 13. One line is therefore 32 x 13 = 416 crystal periods. `B` -- Z9's first
/// output, the crystal halved -- drives the PN2369 that emits the 3.25 MHz CPU
/// clock, so one T-state is two crystal periods and a line is 208 T-states.
///
/// That lands on 15,625.0 Hz, the PAL line rate, exactly. 207 cannot be
/// produced by this chain at all: it needs a non-integer Z10 divisor on either
/// reading of Z9. MAME agrees independently -- `jupace.cpp` sets
/// `screen.set_raw(6.5_MHz_XTAL, 416, 0, 336, 312, 0, 304)`.
const TSTATES_PER_LINE: u32 = 208;
/// Total scanlines per frame (PAL).
///
/// Z10's second half divides the line clock by 8 to give `M`, which clocks Z11
/// (LS393). A 3-input AND on `N`,`O`,`P` gated with `S` clears both halves of
/// Z11 at 39, so a frame is 8 x 39 = 312 lines. MAME's `set_raw` vtotal agrees.
const LINES_PER_FRAME: u32 = 312;
/// Lines from the interrupt, where this crate starts a frame, to the first
/// line of the picture.
///
/// On the circuit diagram (*The Computer Journal* #70) `INT` is `FIELD`
/// inverted, and `FIELD` is `N`,`O`,`P`,`Q`,`R` all high: Z11 at 31, which is
/// line 248 of the counter. The picture is counter lines 0 to 191, because
/// `N` to `R` address the character rows directly and `Q`,`R` together blank
/// them. That leaves 312 - 248 = 64 lines between the two.
const FIRST_ACTIVE_LINE: u32 = LINES_PER_FRAME - 248;
/// One character cell is eight dots at 6.5 MHz: four T-states.
const TSTATES_PER_CELL: u32 = 4;
/// Total T-states per frame.
pub const TSTATES_PER_FRAME: u32 = TSTATES_PER_LINE * LINES_PER_FRAME;

/// Monochrome presentation colours (ARGB32).
///
/// The gray level is an uncalibrated display default, not a measured phosphor
/// colour. Border geometry follows the framebuffer policy documented above.
const WHITE: u32 = 0xFF_CF_CF_CF;
const BLACK: u32 = 0xFF_00_00_00;

/// Jupiter Ace display state.
///
/// Renders the character display to an ARGB32 framebuffer, one character row
/// at a time as [`Display::fetch`] reaches it.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Display {
    /// ARGB32 framebuffer (256x192).
    framebuffer: Vec<u32>,
    /// T-state counter within the current frame.
    tstate_in_frame: u32,
    /// Whether the current frame is complete.
    frame_complete: bool,
    /// Maskable interrupt pending. Asserted at the top of each frame and
    /// held until the CPU acknowledges it, mirroring the real INT line —
    /// a fixed T-state window can be missed if no instruction retires
    /// inside it, which left the Forth ROM spinning for its 50 Hz tick.
    int_pending: bool,
    /// Speaker output state (bit 4 of port $FE).
    pub speaker_state: bool,
}

impl Display {
    #[must_use]
    pub fn new() -> Self {
        Self {
            framebuffer: vec![BLACK; (FB_WIDTH * FB_HEIGHT) as usize],
            tstate_in_frame: 0,
            frame_complete: false,
            int_pending: false,
            speaker_state: false,
        }
    }

    /// Advance one T-state. Returns true when a frame boundary is crossed.
    pub fn tick(&mut self) {
        self.tstate_in_frame += 1;
        if self.tstate_in_frame >= TSTATES_PER_FRAME {
            self.tstate_in_frame = 0;
            self.frame_complete = true;
            self.int_pending = true;
        }
    }

    /// Check and clear the frame-complete flag.
    pub fn take_frame_complete(&mut self) -> bool {
        let complete = self.frame_complete;
        self.frame_complete = false;
        complete
    }

    /// Whether the beam is in the active display area on the current T-state.
    /// Used for contention timing (not needed for the Ace, but kept for
    /// consistency with the framework).
    #[must_use]
    pub fn current_line(&self) -> u32 {
        self.tstate_in_frame / TSTATES_PER_LINE
    }

    /// Fetch and draw the character row the beam is on, if one is due.
    ///
    /// Call it after [`tick`](Self::tick) and before the CPU's T-state. The
    /// circuit diagram loads the 74LS166 shift register when Z9's `B`, `C`
    /// and `D` are all high, the last dot of each cell, so the byte shown for
    /// a column is the one in RAM when that column's four T-states end. The
    /// character code and its pattern are read together: the video RAM's data
    /// lines address the character RAM with no latch between them.
    pub fn fetch(&mut self, video_ram: &[u8], char_ram: &[u8]) {
        let line = self.current_line();
        let Some(row) = line.checked_sub(FIRST_ACTIVE_LINE) else {
            return;
        };
        let tstate = self.tstate_in_frame % TSTATES_PER_LINE;
        if row >= ACTIVE_HEIGHT || tstate == 0 || !tstate.is_multiple_of(TSTATES_PER_CELL) {
            return;
        }
        let column = (tstate / TSTATES_PER_CELL - 1) as usize;
        if column < CHARS_PER_ROW {
            self.draw_cell_row(column, row as usize, video_ram, char_ram);
        }
    }

    /// Draw the whole display from RAM as it stands, without running a frame.
    pub fn render_frame(&mut self, video_ram: &[u8], char_ram: &[u8]) {
        self.framebuffer.fill(BLACK);
        for row in 0..CHAR_ROWS * CHAR_SIZE {
            for column in 0..CHARS_PER_ROW {
                self.draw_cell_row(column, row, video_ram, char_ram);
            }
        }
    }

    /// Draw one eight-dot row of one character cell.
    /// T-states before the one that completes the frame.
    pub(crate) fn tstates_to_frame_end(&self) -> u32 {
        TSTATES_PER_FRAME - 1 - self.tstate_in_frame
    }

    /// Tick and [`fetch`](Self::fetch) for `tstates` T-states, none of which
    /// completes the frame.
    pub(crate) fn run(&mut self, tstates: u32, video_ram: &[u8], char_ram: &[u8]) {
        let end = self.tstate_in_frame + tstates;
        debug_assert!(end < TSTATES_PER_FRAME);
        // Each row's cells are fetched at T-states 4, 8 ... 128 of its line.
        let last_fetch = CHARS_PER_ROW as u32 * TSTATES_PER_CELL;
        let mut from = self.tstate_in_frame + 1;
        while from <= end {
            let line = from / TSTATES_PER_LINE;
            let line_start = line * TSTATES_PER_LINE;
            if (FIRST_ACTIVE_LINE..FIRST_ACTIVE_LINE + ACTIVE_HEIGHT).contains(&line) {
                let to = (end - line_start).min(last_fetch);
                for cell in
                    (from - line_start).div_ceil(TSTATES_PER_CELL).max(1)..=to / TSTATES_PER_CELL
                {
                    let row = (line - FIRST_ACTIVE_LINE) as usize;
                    self.draw_cell_row(cell as usize - 1, row, video_ram, char_ram);
                }
            }
            from = line_start + TSTATES_PER_LINE;
        }
        self.tstate_in_frame = end;
    }

    fn draw_cell_row(&mut self, column: usize, row: usize, video_ram: &[u8], char_ram: &[u8]) {
        let code = video_ram[row / CHAR_SIZE * CHARS_PER_ROW + column];
        let pattern = char_ram[usize::from(code & 0x7F) * CHAR_SIZE + row % CHAR_SIZE];
        let dots = if code & 0x80 != 0 { !pattern } else { pattern };
        let start = (BORDER_TOP as usize + row) * FB_WIDTH as usize
            + BORDER_LEFT as usize
            + column * CHAR_SIZE;
        for (dot, pixel) in self.framebuffer[start..start + CHAR_SIZE]
            .iter_mut()
            .enumerate()
        {
            *pixel = if dots & (0x80 >> dot) != 0 {
                WHITE
            } else {
                BLACK
            };
        }
    }

    /// Reference to the ARGB32 framebuffer.
    #[must_use]
    pub fn framebuffer(&self) -> &[u32] {
        &self.framebuffer
    }

    /// Framebuffer width.
    #[must_use]
    pub fn framebuffer_width(&self) -> u32 {
        FB_WIDTH
    }

    /// Framebuffer height.
    #[must_use]
    pub fn framebuffer_height(&self) -> u32 {
        FB_HEIGHT
    }

    /// Whether an interrupt should fire (top of frame, like the Spectrum).
    ///
    /// The Ace generates a maskable interrupt at the start of each frame
    /// (VSYNC period). This drives the keyboard scan and cursor flash.
    #[must_use]
    pub fn interrupt_active(&self) -> bool {
        // Held from the top of the frame until the CPU acknowledges the
        // interrupt (see `ack_interrupt`), so it cannot be missed.
        self.int_pending
    }

    /// Clear the pending interrupt once the CPU has acknowledged it.
    pub fn ack_interrupt(&mut self) {
        self.int_pending = false;
    }

    /// T-state counter within the frame.
    #[must_use]
    pub fn tstate_in_frame(&self) -> u32 {
        self.tstate_in_frame
    }
}

impl Default for Display {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framebuffer_correct_size() {
        let display = Display::new();
        assert_eq!(display.framebuffer().len(), (FB_WIDTH * FB_HEIGHT) as usize);
    }

    #[test]
    fn frame_complete_after_full_frame() {
        let mut display = Display::new();
        for _ in 0..TSTATES_PER_FRAME {
            display.tick();
        }
        assert!(display.take_frame_complete());
        assert!(!display.take_frame_complete()); // cleared after take
    }

    #[test]
    fn render_blank_screen() {
        let mut display = Display::new();
        let video_ram = vec![0u8; VIDEO_RAM_SIZE];
        let char_ram = vec![0u8; CHAR_RAM_SIZE];
        display.render_frame(&video_ram, &char_ram);
        // Character 0 with all-zero pattern = all black
        assert!(display.framebuffer().iter().all(|&p| p == BLACK));
    }

    #[test]
    fn render_solid_character() {
        let mut display = Display::new();
        let mut video_ram = vec![0u8; VIDEO_RAM_SIZE];
        let mut char_ram = vec![0u8; CHAR_RAM_SIZE];
        // Define character 1 as a solid block
        for row in 0..8 {
            char_ram[8 + row] = 0xFF;
        }
        // Place character 1 at position (0,0)
        video_ram[0] = 1;
        display.render_frame(&video_ram, &char_ram);
        // Top-left active 8x8 should be white (offset into the border).
        let active_start = BORDER_TOP as usize * FB_WIDTH as usize + BORDER_LEFT as usize;
        for y in 0..8 {
            for x in 0..8 {
                let idx = active_start + y * FB_WIDTH as usize + x;
                assert_eq!(display.framebuffer()[idx], WHITE);
            }
        }
    }

    #[test]
    fn inverse_character() {
        let mut display = Display::new();
        let mut video_ram = vec![0u8; VIDEO_RAM_SIZE];
        let char_ram = vec![0u8; CHAR_RAM_SIZE]; // char 0 = all zero pattern
        // Place inverse of character 0 (code 0x80)
        video_ram[0] = 0x80;
        display.render_frame(&video_ram, &char_ram);
        // Inverse of all-zero pattern = all white in the active region.
        let active_start = BORDER_TOP as usize * FB_WIDTH as usize + BORDER_LEFT as usize;
        for y in 0..8 {
            for x in 0..8 {
                let idx = active_start + y * FB_WIDTH as usize + x;
                assert_eq!(display.framebuffer()[idx], WHITE);
            }
        }
    }

    /// The video counter chain produces the PAL line rate exactly. Anything
    /// else means a divisor has been changed away from the circuit diagram.
    ///
    /// Crystal 6.5 MHz; Z9 divides by 32; Z10's first half is cleared at 13 by
    /// the AND on `G`,`I`,`J`. 32 x 13 = 416 crystal periods per line, and the
    /// CPU runs at the crystal halved, so a line is 208 T-states.
    #[test]
    fn the_line_rate_is_the_pal_line_rate() {
        const CRYSTAL_HZ: u32 = 6_500_000;
        const CRYSTAL_PERIODS_PER_TSTATE: u32 = 2;

        let periods_per_line = TSTATES_PER_LINE * CRYSTAL_PERIODS_PER_TSTATE;
        assert_eq!(periods_per_line, 416, "Z9 divide by 32 x Z10 divide by 13");
        assert_eq!(
            CRYSTAL_HZ % periods_per_line,
            0,
            "a line rate that is not a whole number of crystal periods cannot \
             come from a binary counter chain",
        );
        assert_eq!(CRYSTAL_HZ / periods_per_line, 15_625, "PAL line rate");
    }

    /// Z10's second half divides lines by 8; Z11 is cleared at 39 by the AND on
    /// `N`,`O`,`P` gated with `S`. 8 x 39 = 312.
    #[test]
    fn the_frame_is_eight_times_the_z11_terminal_count() {
        assert_eq!(LINES_PER_FRAME, 8 * 39);
        assert_eq!(TSTATES_PER_FRAME, 64_896);
    }
}
