# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.49.6](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.49.5...emu198x-runtime-jupiter-ace-v0.49.6) - 2027-01-02

### Fixed

- type a long line into Forth without losing the next one

## [0.49.5](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.49.4...emu198x-runtime-jupiter-ace-v0.49.5) - 2026-12-30

### Fixed

- resume Jupiter Ace snapshots whose stack isn't in the file

## [0.49.4](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.49.3...emu198x-runtime-jupiter-ace-v0.49.4) - 2026-12-30

### Performance

- run the Jupiter Ace with a fifth less processor time

## [0.49.3](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.49.2...emu198x-runtime-jupiter-ace-v0.49.3) - 2026-12-30

### Fixed

- let Jupiter Ace snapshots take keys and play

### Performance

- run the Jupiter Ace with 71% less processor time

## [0.49.2](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.49.1...emu198x-runtime-jupiter-ace-v0.49.2) - 2026-12-23

### Added

- export what the Jupiter Ace saves to tape

## [0.49.1](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.49.0...emu198x-runtime-jupiter-ace-v0.49.1) - 2026-12-23

### Added

- load Jupiter Ace programs from tape

## [0.49.0](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.48.9...emu198x-runtime-jupiter-ace-v0.49.0) - 2026-12-22

### Added

- [**breaking**] recognise ROMs by checksum and move to shell 0.45

## [0.48.9](https://github.com/emu198x/jupiter-ace/compare/emu198x-runtime-jupiter-ace-v0.48.8...emu198x-runtime-jupiter-ace-v0.48.9) - 2026-12-22

### Fixed

- draw each character as the beam reaches it

### Changed

- First release under the `emu198x-runtime-jupiter-ace` name. Until now the crate was
  `runtime-jupiter-ace`, versioned with the Emu198x suite and unpublished.
- Advance live-machine snapshots to version 4 for the beeper integration state; older snapshots cannot resume part-way through an output-sample window
- Advance live-machine snapshots to version 3 and rehydrate the Z80 walker sequence before resumed execution; version 2 cannot preserve accepted interrupt response identity

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/runtime-jupiter-ace-v0.2.0) - 2026-06-04

### Added

- Z80 group on the shared debug tools (9 machines + Sord M5)
- *(parity)* Jupiter Ace / Acorn Atom / Oric Atmos / SVI-328 operational parity

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- rustfmt the workspace clean
