# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.49.3](https://github.com/emu198x/jupiter-ace/compare/emu198x-machine-jupiter-ace-v0.49.2...emu198x-machine-jupiter-ace-v0.49.3) - 2026-12-30

### Performance

- run the Jupiter Ace with 71% less processor time

## [0.49.2](https://github.com/emu198x/jupiter-ace/compare/emu198x-machine-jupiter-ace-v0.49.1...emu198x-machine-jupiter-ace-v0.49.2) - 2026-12-23

### Added

- export what the Jupiter Ace saves to tape

## [0.49.1](https://github.com/emu198x/jupiter-ace/compare/emu198x-machine-jupiter-ace-v0.49.0...emu198x-machine-jupiter-ace-v0.49.1) - 2026-12-23

### Added

- load Jupiter Ace programs from tape
- connect the Jupiter Ace's cassette port

## [0.49.0](https://github.com/emu198x/jupiter-ace/compare/emu198x-machine-jupiter-ace-v0.48.9...emu198x-machine-jupiter-ace-v0.49.0) - 2026-12-22

### Added

- [**breaking**] recognise ROMs by checksum and move to shell 0.45

## [0.48.9](https://github.com/emu198x/jupiter-ace/compare/emu198x-machine-jupiter-ace-v0.48.8...emu198x-machine-jupiter-ace-v0.48.9) - 2026-12-22

### Fixed

- draw each character as the beam reaches it

### Changed

- First release under the `emu198x-machine-jupiter-ace` name. Until now the crate was
  `machine-jupiter-ace`, versioned with the Emu198x suite and unpublished.

### Fixed

- Integrate the one-bit speaker level over each 48 kHz output window so high-frequency edges attenuate instead of aliasing at full scale

### Added

- Direct CPU-cadence regression proving that a `NOP` consumes four machine T-states

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/machine-jupiter-ace-v0.2.0) - 2026-06-04

### Added

- Z80 group on the shared debug tools (9 machines + Sord M5)
- *(borders)* jupiter ace — TV-visible frame with white border
- extract Jupiter Ace from donor codebase

### Fixed

- Jupiter Ace boots to its cursor
- *(z80)* reliable single-instruction stepping via a retirement counter

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- *(z80)* collapse per-machine stepping into a shared Z80Stepper trait
- rustfmt the workspace clean
- clear remaining workspace clippy issues
- tail of the clippy autofix sweep
- *(jupiter-ace)* document display as deliberately inline (not a chip)
