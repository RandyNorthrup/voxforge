# Changelog

All notable changes to VoxForge are tracked here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning follows
[SemVer](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- GUI redesigned as a dark studio interface: banner art, one-tap preset
  buttons, eight draggable dials, input level meter, live indicator, and
  big Start live button. GUI binary is now Windows GUI subsystem — no
  console window appears when it runs.

### Added

- GUI Save custom / Load custom buttons persisting slider settings to
  `custom.json` with validation.
- DSP latency test (10 ms block under the 50 ms budget) and CLI WAV
  round-trip integration tests.
- `AGENTS.md` canonical instructions; `CLAUDE.md` defers to it.
- `cargo machete` dead-dependency gate now installed and green.

## [0.1.0] - 2026-11-28

First beta. Windows-first standalone vocoder with GUI and CLI sharing one
DSP core.

### Added

- Eight presets: robot, alien, monster, batman, cowboy, deep-monster,
  clean, singing, each with a matching JSON file in `presets/`.
- Live GUI (`crates/gui`) with preset buttons, six custom sliders, and
  mic monitoring via CPAL.
- File CLI (`crates/cli`) with `--preset`, `--preset-file`, `--input`,
  `--output`, and `--list-presets`.
- DSP core (`crates/dsp`) with channel vocoder band filterbank, pitch,
  formant, distortion, chorus, and dry/wet mix.
- CI with format, clippy pedantic, tests, release build, audit, deny,
  gitleaks, and a weekly Codex Security repository scan.
- README with banner, downloads and stars badges, and verified commands.

### Notes

- No code signing. Windows SmartScreen may warn on first run.
- Transitive unmaintained warnings from `egui` tracked via `cargo audit`;
  revisit before 1.0.
- Live latency target under 50 ms; listening checks pending at M2.
