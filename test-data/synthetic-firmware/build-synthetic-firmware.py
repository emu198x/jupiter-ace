#!/usr/bin/env python3
"""Build synthetic, fully-free firmware images that prove a machine boots.

The Jupiter Ace manufacturer ROM cannot be copied to a public CI runner. So
the claim that matters most — "does this machine start at all" — is the
one public CI can least often check.

A synthetic firmware image answers a weaker but real version of it. The
machine crate takes its ROM as bytes, so the ROM socket can hold code this
project wrote. That proves the reset vector is fetched, the ROM is readable
where the memory map says it is, the CPU executes, the video hardware takes
its programming, and a frame reaches the framebuffer.

**It does not prove the manufacturer's firmware boots.** That is a different
and stronger claim, available only where the real ROM may be distributed.
The two should be worded differently wherever they are reported.

The Ace has no background register: its character set is in RAM, so one
redefined glyph floods the screen.

Each image is paired with a control image that spins immediately without
touching any hardware. The control is what "the firmware never ran" looks
like, and it renders black. That is the comparison the expected colour is
chosen against; it is not guesswork about what a hung machine would show.

Run with no arguments to write the images; `--check` rebuilds and compares
instead, for CI.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def _z80_rom(program: bytes, size: int = 0x2000) -> bytes:
    """A Z80 ROM at $0000 — reset lands on the first byte, no vector needed."""
    rom = bytearray(b"\xFF" * size)
    rom[:len(program)] = program
    return bytes(rom)


def jupiter_ace() -> bytes:
    """Jupiter Ace, 8 KiB ROM at `$0000`.

    The Ace's character set lives in RAM at `$2C00`, not ROM. So there is
    nothing to fill in video RAM at all: redefining glyph 0 as eight solid
    bytes floods the screen, because power-on video RAM already holds glyph
    0 everywhere. Eight stores, rather than a loop over a whole screen.

    The Ace is monochrome, so the flood is ink rather than colour.
    """
    return _z80_rom(bytes([
        0xF3,                     # di
        0x21, 0x00, 0x2C,         # ld hl,$2C00      glyph 0
        0x06, 0x08,               # ld b,8
        0x36, 0xFF,               # l1: ld (hl),$FF
        0x23,                     # inc hl
        0x10, 0xFB,               # djnz l1
        0x18, 0xFE,               # jr $
    ]))


def spin_only_z80() -> bytes:
    """The same socket, spinning immediately. Renders black."""
    return _z80_rom(bytes([0xF3, 0x18, 0xFE]))


IMAGES = {
    "jupiter-ace.rom": jupiter_ace,
    "jupiter-ace-control.rom": spin_only_z80,
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, default=HERE)
    parser.add_argument(
        "--check",
        action="store_true",
        help="rebuild and compare with the committed images instead of writing",
    )
    args = parser.parse_args()

    drifted = []
    for name, build_image in IMAGES.items():
        path = args.out_dir / name
        image = build_image()
        if args.check:
            current = path.read_bytes() if path.exists() else b""
            if current != image:
                drifted.append(name)
        else:
            path.write_bytes(image)
            print(f"wrote {path} ({len(image)} bytes)")

    if drifted:
        print(f"synthetic firmware has drifted: {', '.join(drifted)}", file=sys.stderr)
        print(f"Run `python3 {Path(__file__).name}` and commit.", file=sys.stderr)
        return 1
    if args.check:
        print(f"synthetic firmware images are current ({len(IMAGES)})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
