<div align="center">

<img src="assets/banner.svg" alt="VoxForge banner" width="900">

# VoxForge

Standalone Rust vocoder with instant one-click voice effects — **robot, alien, monster, batman, cowboy** — plus clean pro presets for singing and voice-over. Live mic and WAV-to-WAV modes in one app. GUI + CLI. Windows first. `0.1.0` beta.

[![Build](https://img.shields.io/github/actions/workflow/status/RandyNorthrup/voxforge/ci.yml?branch=main)](https://github.com/RandyNorthrup/voxforge/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/RandyNorthrup/voxforge)](https://github.com/RandyNorthrup/voxforge/releases)
[![Downloads](https://img.shields.io/github/downloads/RandyNorthrup/voxforge/total)](https://github.com/RandyNorthrup/voxforge/releases)
[![Stars](https://img.shields.io/github/stars/RandyNorthrup/voxforge)](https://github.com/RandyNorthrup/voxforge/stargazers)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-1.99.1-orange)

</div>

## Features

- Eight one-click presets: `robot`, `alien`, `monster`, `batman`, `cowboy`, `deep-monster`, `clean`, `singing`
- Live mode: mic in, processed voice out; DSP runs each 10 ms block in a fraction of a millisecond (end-to-end latency depends on your audio hardware)
- File mode: WAV in, WAV out with the same engine
- Custom controls: pitch, formant, distortion, chorus, dry mix, output gain + save/load JSON presets
- Fully offline. No account, no telemetry, no network at runtime
- One shared DSP core for GUI and CLI — no duplicate processing paths

## Requirements

- Windows 10/11 (64-bit) with a microphone and speakers
- Rust 1.99.1 (see `rust-toolchain.toml` if present) for building from source

## Install

Download the latest release zip from [Releases](https://github.com/RandyNorthrup/voxforge/releases) and unzip it, or build from source:

```powershell
git clone https://github.com/RandyNorthrup/voxforge.git
cd voxforge
cargo build --release --workspace
```

Binaries land in `target\release\`: `voxforge-gui.exe` and `voxforge-cli.exe`.

## Usage

### GUI (live mic)

```powershell
cargo run -p voxforge-gui --release
```

Pick a preset, tune the sliders, press **Start live**, speak into the mic. Press **Stop live** to release the device. Use **Save custom** / **Load custom** to persist your slider settings to `custom.json` in the current folder.

### CLI (WAV files)

```powershell
cargo run -p voxforge-cli -- --list-presets
cargo run -p voxforge-cli -- --preset robot --input in.wav --output out.wav
cargo run -p voxforge-cli -- --preset-file presets/robot.json --input in.wav --output out.wav
```

Presets live in [`presets/`](presets/). Copy one and edit the JSON values to make a custom preset — out-of-range values are rejected with an error, never silently replaced with defaults.

## Development

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --workspace
cargo audit
cargo deny check
cargo machete
gitleaks detect --no-git --verbose
```

Project layout:

```text
crates/dsp    pure DSP: presets, channel vocoder, fx chain
crates/cli    file-based CLI (clap + hound)
crates/gui    live GUI (eframe + cpal)
presets/      built-in preset JSON files
```

See [`PROJECT_BRIEF.md`](PROJECT_BRIEF.md) for the product contract and [`PLAN.md`](PLAN.md) for architecture, gates, and red-drill evidence.

## Security

See [`SECURITY.md`](SECURITY.md) for vulnerability reporting. Codex Security and supply-chain checks run in CI (see [`.github/workflows/`](.github/workflows/)).

## License

MIT — see [`LICENSE`](LICENSE). If the file is missing, the workspace crates declare `license = "MIT"`.

## Status

`0.1.0` beta. Expect rough edges. If mic and speakers run at different sample rates (for example 44.1 kHz mic with 48 kHz speakers), pitch will be slightly off; match them in Windows sound settings. Live audio device errors are printed to the console. Preset quality and macOS/Linux support are the next milestones.
