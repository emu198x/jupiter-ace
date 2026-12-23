# jupiter-ace

The Jupiter Ace as Rust crates: the board and a headless runtime.

| Crate | What it is | Registry |
|---|---|---|
| [`emu198x-machine-jupiter-ace`](https://github.com/emu198x/jupiter-ace/tree/main/crates/emu198x-machine-jupiter-ace) | The machine: Z80A, Forth ROM, RAM, character display, keyboard, speaker and cassette port | [crates.io](https://crates.io/crates/emu198x-machine-jupiter-ace) |
| [`emu198x-runtime-jupiter-ace`](https://github.com/emu198x/jupiter-ace/tree/main/crates/emu198x-runtime-jupiter-ace) | Family metadata, snapshots, `.ace` and `.tap` loading and the headless runtime wrapper | [crates.io](https://crates.io/crates/emu198x-runtime-jupiter-ace) |

Part of [Emu198x](https://emu198x.github.io/), a family of cycle-accurate
retro-computing emulators. The Emu198x Jupiter Ace binary and the browser
fleet use these crates.

## What it models

The machine crate holds the whole board and the runtime crate wraps it for
the shell. The Ace has no dedicated video chip, so the display is written
inline in the machine crate rather than wrapped as a chip.

- **CPU:** a Z80A at 3.25 MHz.
- **Memory:** an 8 KB Forth ROM, 1 KB of video RAM, 1 KB of character RAM
  holding 128 redefinable glyphs, 1 KB of base RAM and optional expansion RAM
  at `$4000` and up.
- **Display:** 32 by 24 characters, 256 by 192 pixels, monochrome. Codes 128
  to 255 show the inverse of codes 0 to 127. The frame is PAL: 312 lines of
  208 T-states, or 64,896 T-states, about 50.3 Hz.
- **Sound:** a one-bit speaker latch. An even-port `OUT` sets it and an `IN`
  clears it.
- **Keyboard:** an 8 by 5 matrix scanned through port `$FE`. The Ace's layout
  differs from the Spectrum's at the outer half-rows.
- **Cassette:** the EAR input is bit 5 of an even-port `IN`, and the MIC
  output is bit 3 of an even-port `OUT`. A tape deck plays the signal the
  ROM's own `SAVE` records, so `LOAD` runs in the ROM at its real speed. A
  recorder hears what `SAVE` sends and turns it back into blocks.
- **Runtime:** three presets, with 3 KB, 16 KB and 48 KB of RAM, plus
  snapshots, `.ace` snapshot loading and `.tap` tapes with play, stop and export of
  saved files.

The crates ship no ROM. You supply it.

The runtime recognises the ROMs in MAME's `jupace` set by checksum, so it finds
them in the ROM directory as zips or loose files under any name.

The presets differ only in RAM. The source names no ROM or board revision,
and I have not checked whether there were any.

## Using it

```rust
use emu198x_machine_jupiter_ace::JupiterAce;

// The 8 KB Forth ROM. The second argument is the expansion RAM in bytes.
let rom = std::fs::read("ace.rom").expect("ROM image");
let mut ace = JupiterAce::new(rom, 16 * 1024).expect("an 8 KB ROM");

// Run one PAL frame. The return value is the T-states it took.
let tstates = ace.run_frame();
```

The [API documentation](https://docs.rs/emu198x-machine-jupiter-ace) is on
docs.rs. The [runtime crate](https://docs.rs/emu198x-runtime-jupiter-ace) is
the one the shell drives.

## How it is checked

Each row is a group of tests in the crates'
[`tests/`](https://github.com/emu198x/jupiter-ace/tree/main/crates)
directories or in their source files. The ROM is copyrighted and not in the
repository. The row marked "needs ROM" is `#[ignore]`d and runs only on a
machine that has it, so it does not run on the public CI.

| Area | Checked against |
|---|---|
| Character polarity | The *Jupiter Cantab User's Manual* (1982), chapter 12, and MAME's `cantab/jupace.cpp`. MAME is an implementation, not a measurement of hardware |
| Keyboard layout and Symbol Shift legends | MAME's `jupace.cpp`, and the real ROM: the source comments say the alphabet and Symbol Shift with every key were typed and read back from character RAM |
| Display timing | Source comments derive 208 T-states a line and 312 lines from the board's divider chain and say MAME's `set_raw` agrees |
| Display fetch timing | The circuit diagram in *The Computer Journal* #70: each character row is loaded on the last dot of its cell, and the picture starts 64 lines after the interrupt. No machine has been measured |
| Z80 clock rate | The architectural cost of a steady stream of the simplest instruction. No source is named |
| ROM boot (needs ROM) | The cold start copying the character set into character RAM, and a mostly blank screen with one cursor block. It compares with no image |
| Start-up with project-written firmware | That the CPU runs from reset, character RAM takes writes, the video fetches them and a frame appears. The test says it does not show the real firmware boots |
| `.ace` snapshot loading | Jupiter Ace Resource Site, "FAQ: ACE snapshot file format" <https://jupiter-ace.co.uk/faq_ace_snapshot_format.html>, named in the test header |
| Tape signal (needs ROM) | The pulses the real ROM writes to the MIC line during `SAVE`: the deck plays the same number, each within 4 T-states. A word saved on one machine loads and runs on another |
| Tape saving (needs ROM) | The real ROM saves two files, with a saved state taken part-way through the first. The exported `.tap` loads into another machine and its word runs |
| Tape loading | By hand on 23 December 2026: the real ROM loaded 185 of the 190 tapes in TOSEC's Ace sets. Three of the others are bad dumps, which it refuses. One stores no parity bytes, and one has a name that can't be typed |
| Presets and memory maps | Synthetic images: that each preset installs its own memory map and frame budget |
| Save and restore | The unit tests only |

No test here compares the crates with a recording from a real Jupiter Ace.

## Known accuracy bugs

Every Emu198x chip shares one issue tracker, in the
[emulator's repository](https://github.com/emu198x/emu198x/issues?q=is%3Aissue%20is%3Aopen%20label%3Achip%3Ajupiter-ace),
where this repository's issues carry the `chip:jupiter-ace` label. This list
was last checked against it on 10 December 2026.

No accuracy bugs are open against these crates.

## Uncertainties

These are places where I don't know that the crates are right.

- **Which RAM wins a clash.** The *Users Manual* (1982) says a CPU access to
  the lower address range takes the RAM from the display and can show as white
  dots, and one to the upper range waits for the display. Neither effect is
  modelled, and the length of the wait has not been measured.
- **The display grey.** The white level is an uncalibrated default. The
  source says it is not a measured phosphor colour.
- **The copyright glyph.** Symbol Shift with `i` is left out of the typing
  table. The cell is right and MAME names the glyph, but nothing in the tree
  verifies what the Ace draws for `$7F`.
- **The tape input's polarity.** The ROM looks for edges, so it can't show
  which way round the EAR and MIC lines are, or what an idle EAR line reads.
  It reads 1 here.
- **Third-party RAM.** The 16 KB and 48 KB presets do not qualify
  third-party RAM-pack decoding.
  ([emu198x#288](https://github.com/emu198x/emu198x/issues/288))

## Not modelled

- **Expansion ROM cartridges and timed tape images.** Forth-extension
  cartridges, and timed or TZX-style tapes, are not supported.
  ([emu198x#288](https://github.com/emu198x/emu198x/issues/288))

## Reporting a difference from real hardware

Open an issue on
[emu198x/emu198x](https://github.com/emu198x/emu198x/issues/new/choose),
whether you use these crates on their own or inside the emulator. This
repository takes pull requests but not issues, so that every report is in
one place and nobody has to know which chip is at fault before filing.

The most useful reports name the Ace's RAM fitted, include the program or
Forth words that show the difference, and say what real hardware does and how
you know: a manual page, a recording, or a test from a suite.

## Contributing

See the [contributing guide](https://github.com/emu198x/.github/blob/main/CONTRIBUTING.md).
A fix should cite the hardware source it follows and come with a test that
fails without it.

## Releases and licence

Each crate is versioned on its own and bumps only when it changes; see the
changelog in each crate's directory, for example the
[machine crate's](https://github.com/emu198x/jupiter-ace/blob/main/crates/emu198x-machine-jupiter-ace/CHANGELOG.md).
Releases go through release-plz: merging its release pull request tags the
crates and publishes them.

Licensed GPL-2.0-or-later.
