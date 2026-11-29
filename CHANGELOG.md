# Changelog

All notable changes to VoxForge are tracked here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versioning follows
[SemVer](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- `SHA256SUMS.txt` on releases uses line feeds, so `sha256sum -c` accepts it.
  The 0.2.0 file was replaced with a corrected copy carrying the same hashes.

## [0.2.0] - 2026-11-29

VoxForge is now a voice changer. Character voices transform your own voice
live. In 0.1.0 every voice replaced it with a synthesizer.

### Added

- Voice transformer engine. It moves pitch and formant independently, so a
  deeper voice sounds like a larger person and a higher one like a smaller
  person. It also controls intonation range, growl, whisper, pitch correction
  to a key and scale, and doubled, harmony and octave layers.
- A larger voice library in five sections: People, Creatures, Machines,
  Devices & places, and Studio vocals. New voices include Ring Announcer,
  Movie Announcer, Giant, Whisper, Pirate, Demon, Telephone, Megaphone,
  Cathedral, Hard Tune and Harmony.
- Effects: three-band EQ, low and high cut, ring modulator, bit crusher, echo
  and reverb, alongside the existing drive, chorus and compressor.
- Microphone input gain, noise gate and a bypass switch.
- Save, name, search, import, export and delete your own voices.
- Recording of the changed voice to WAV, and conversion of existing WAV files
  from the studio.
- A second playback device, so you can hear yourself while the voice goes to
  a virtual cable for Discord, OBS, Zoom or a game.
- MIDI: polyphonic keys and an on-screen piano that set the sung pitch,
  pitch bend, sustain, knob assignments with MIDI Learn and soft pickup for
  every voice control, and pads or program changes that select voices.
- OSC remote control with a TouchOSC layout, including an address for every
  voice control.
- Windows installer that needs no administrator rights, a portable zip and
  SHA-256 checksums on every release.
- The studio remembers devices, the selected voice and microphone settings,
  and writes unexpected failures to a crash log.
- Command line: 8 to 32-bit PCM and 32-bit float WAV, `--set` to override any
  control, `--notes` to sing held notes, `--gate`, `--input-gain`,
  `--list-controls` and `--list-presets --details`.
- Screen-reader names and states for every control, full keyboard operation,
  and contrast that meets WCAG 2.2 AA.

### Changed

- Batman, Cowboy, Monster, Deep Monster and Alien now transform your real
  voice. Clean and Singing now keep your natural voice with studio processing.
  The original synthesized talkbox sound is the new Talkbox voice. Robot stays
  a synthesizer.
- Voices are JSON files. Adding a file to `presets/` adds a voice to the
  studio, the command line and the TouchOSC layout.
- Stereo WAV files are processed as one centered voice and written to both
  channels.
- The studio selects the microphone and playback device you choose, converts
  between their sample rates, and keeps a 30 ms reserve so one late buffer
  does not interrupt the audio.

### Fixed

- Touching a MIDI key or pad no longer silences the voice until the app is
  restarted. Releasing every key returns to your own pitch.
- Turning a MIDI knob or dragging a slider no longer cuts into the audio.
- Brief audio buffer overruns are counted quietly. They used to stop on
  screen as a microphone error.
- MIDI devices are scanned in the background, so a slow driver cannot stall
  the window.
- The release badge in the README points at the latest release.

### Removed

- The fixed voice count in the library heading and documentation.
- `custom.json` in the working folder. Saved voices live in
  `%LOCALAPPDATA%\VoxForge\voices`. Use **Import…** to bring in an older file.

### Notes

- The installer and executables are not code-signed. Windows SmartScreen may
  ask for confirmation on first run.
- VoxForge changes the sound of a voice. Accent, wording and delivery remain
  the performer's.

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

[Unreleased]: https://github.com/RandyNorthrup/voxforge/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/RandyNorthrup/voxforge/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/RandyNorthrup/voxforge/releases/tag/v0.1.0
