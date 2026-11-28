# Changelog

All notable changes to VoxForge are tracked here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning follows
[SemVer](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Eighteen synthetic character masks across People, Creatures and Machines. Studio presets include pitch-following Singing, Vocal Double, Voiceover and Broadcast, plus Clean talkbox.
- Polyphonic USB MIDI and on-screen piano, velocity, sustain, pitch bend, eight assignable control changes and soft pickup. MPK mini detection and MIDI Learn work locally.
- Optional OSC remote control for preset selection, formant/grit XY control and input/output meters. Includes a four-page TouchOSC layout.
- AccessKit control-tree, contrast, target size and responsive layout checks.
- Selectable microphone and playback destination, VB-CABLE routing shortcut, independent input/output meters, local demo voice and device errors in the window.
- Responsive studio layout, keyboard-operable tuning, validated custom preset storage, and a shared source for shipped presets and CLI JSON.

### Changed

- Corrected all six People defaults to a single speech-tracked glottal source.
  Removed the extra octave from Batman, the harmony from Herald, the doubled
  voices from Elder and Ringmaster, and automatic vibrato, chorus and drive
  from the group. The library now identifies these as live vocoder sketches.

- Replaced the original weak wet signal with spectral-envelope resynthesis. Factory masks regenerate both pitched speech and consonants. Natural vocal processing is explicitly selectable.
- Live audio uses bounded sample transfer, sample format conversion and clock compensation. WAV processing compensates the spectral analysis delay.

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
