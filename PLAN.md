# VoxForge Plan

How the confirmed [`PROJECT_BRIEF.md`](./PROJECT_BRIEF.md) is delivered. Update
this file when scope, stack or gates change. Release history is in
[`CHANGELOG.md`](./CHANGELOG.md).

## Architecture

```text
voxforge-dsp    voice engine, effects, voice files, WAV conversion (no device access)
voxforge-cli    command line over voxforge-dsp
voxforge-gui    studio app: audio devices, MIDI, OSC, library, recording
```

Live audio and file conversion both call `voxforge_dsp::Vocoder::process_block`.
There is one processing path.

### Signal path

```text
microphone → input gain → noise gate → rumble filter
           → engine (one of four)
           → ring mod → drive → bit crush → EQ and band limits → compressor → chorus
           → dry mix → echo → reverb → output gain → key gate → soft limiter
```

| Engine | What it does | Added delay at 48 kHz |
|---|---|---|
| `morph` | Transforms the performer's own voice (pitch-synchronous overlap-add) | 21 to 41 ms, by formant |
| `vocal` | The performer's voice with effects only | none |
| `tracked` | Synthetic carrier that follows the performer's pitch | 21 ms |
| `vocoder` | Synthetic carrier at a fixed pitch | 21 ms |

### Voice transformer (`psola.rs`, `pitch.rs`)

- A YIN analysis on a band-limited copy of the voice, decimated to about
  8 kHz, reports the period and whether the sound is voiced every 4 ms.
- Pitch marks are placed one period apart and aligned to where the waveform
  repeats. Consonants and silence get marks every 4 ms.
- Each mark yields a two-period grain. Grain spacing sets the pitch. Grain
  playback speed sets the formant. With neutral settings the output equals
  the input after the stated delay, which a test asserts.
- Voicing is detected about 15 ms late. Marks placed in that window and not
  yet used are laid out again, so word onsets are shifted with the rest.
- Held notes replace the pitch target. Each held note is one stream of
  grains, up to eight.
- Whisper comes from the spectral engine driven by noise, delayed to line up.

### Voices as data

Every JSON file in `presets/` is embedded by `crates/dsp/build.rs`. A voice
carries its own title, description, color and library section. The studio,
the command line and `tools/make_touchosc.py` all read the same files.
`param.rs` is the single table of control names and ranges used by
validation, sliders, MIDI assignments, OSC and `--set`.

### Live audio (`crates/gui/src/audio.rs`)

The capture callback runs the voice and pushes samples into lock-free ring
buffers: one per playback device, and one for the recorder. Each playback
callback resamples from its buffer to the device rate with a small clock
correction and keeps a 30 ms reserve. The demo voice is produced by a paced
thread through the same sinks. Late buffers are counted, never raised as
errors. The recorder drains its buffer on its own thread.

### MIDI (`crates/gui/src/midi.rs`, `mapping.rs`)

The driver callback updates atomics for held notes and bend, read by the
audio thread, and sends knob, pad and program events over a channel to the
studio. The callback is wrapped so a panic cannot unwind into the operating
system. Port scanning runs on a background thread.

## Resolved technical decisions

| Decision | Choice | Notes |
|---|---|---|
| Language | Rust, edition 2021 | Developed on 1.99.1 |
| Audio devices | `cpal` 0.18.2 | WASAPI shared mode |
| Lock-free queue | `rtrb` 0.4.1 | Preallocated |
| MIDI | `midir` 0.11.2 | WinMM backend |
| OSC | `rosc` 0.11.4 | Off until connected |
| GUI | `eframe` and `egui` 0.37.0 | AccessKit for UI Automation |
| File dialogs | `rfd` 0.18.0 | Native Windows dialogs |
| WAV | `hound` 3.5.1 | 8 to 32-bit PCM and 32-bit float |
| FFT | `rustfft` 6.4.1 | Spectral engine only |
| CLI parser | `clap` 4.6.10 | |
| Voice files | `serde`, `serde_json` | Unknown fields are ignored, new fields default |
| Executable icon | `winresource` 0.1.34 | Build dependency |
| Installer | Inno Setup 6 | Per-user, no administrator prompt |
| License | MIT | |

All versions are pinned in `Cargo.toml` and locked in `Cargo.lock`.

## Quality gates

| Gate | Command |
|---|---|
| Format | `cargo fmt --all -- --check` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` (pedantic) |
| Tests | `cargo test --workspace` |
| Release build | `cargo build --release --workspace` |
| Unused dependencies | `cargo machete` |
| Advisories and licenses | `cargo audit`, `cargo deny check` |
| Secrets | `gitleaks git --redact` in CI, `gitleaks detect --no-git` locally |
| TouchOSC layout | `python tools/make_touchosc.py --check` |
| Installer | `ISCC installer\voxforge.iss` |

CI runs all of them on every pull request and on `main`, and `main` only
accepts pull requests whose checks pass. GitHub also runs CodeQL, secret
scanning and Dependabot (see [`GITHUB-SETUP.md`](./GITHUB-SETUP.md)). The release workflow
runs on a `v*.*.*` tag, checks the tag against the crate version, and
publishes the installer, the portable zip and `SHA256SUMS.txt`.

### Lint exceptions

Numeric casts in the DSP live in `crates/dsp/src/num.rs`, one helper per
conversion, each with the range that makes it exact. The remaining
exceptions name their rule and reason at the operation: device sample rates
converted to `f32`, PCM sample conversion in `wav.rs` and the recorder, and
the two-list return type in `mapping.rs`.

### Known advisories

`cargo audit` reports unmaintained transitive crates pulled in by `egui`
and `eframe`. They are allowed warnings and are revisited on each `egui`
update.

## Verification

- Unit and integration tests cover the transformer (pitch accuracy, formant
  preservation, identity, held notes, pitch correction, growl), every effect,
  every voice file at several sample rates, block-size independence, the
  MIDI receiver including a fuzz over arbitrary bytes, soft pickup, saved
  voices and settings, the audio bridge under irregular delivery, and the
  accessibility tree at two window widths.
- Measurements on real recordings, the live device checks and the limits
  of both are in [`docs/verification`](./docs/verification/).

## Open items

- Code signing certificate. Until then SmartScreen asks for confirmation.
- Brief journey 11 asks for accent and delivery to change from a neutral
  read. The live transformer does not do that, and no live method does. See
  the decision ledger in the brief.
- End-to-end latency through physical devices depends on their buffers and
  is reported in the verification notes for the test machine only.
- The Codex Security workflow needs the `CODEX_SECURITY_API_KEY` secret
  before it scans. See [`GITHUB-SETUP.md`](./GITHUB-SETUP.md).

## Definition of done

Acceptance criteria observed, tests and gates green, docs and
`CHANGELOG.md` updated, and measurements filed for audio changes.
