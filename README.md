<div align="center">

<img src="assets/banner.svg" alt="VoxForge banner" width="900">

# VoxForge

Windows live voice studio with 18 character masks, five studio vocals, an on-screen piano and USB MIDI performance controls. Audio processing runs on your PC.

[![Build](https://img.shields.io/github/actions/workflow/status/RandyNorthrup/voxforge/ci.yml?branch=main)](https://github.com/RandyNorthrup/voxforge/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/RandyNorthrup/voxforge)](https://github.com/RandyNorthrup/voxforge/releases)
[![Downloads](https://img.shields.io/github/downloads/RandyNorthrup/voxforge/total)](https://github.com/RandyNorthrup/voxforge/releases)
[![Stars](https://img.shields.io/github/stars/RandyNorthrup/voxforge)](https://github.com/RandyNorthrup/voxforge/stargazers)
[![License](https://img.shields.io/badge/license-MIT-green)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-1.99.1-orange)

</div>

## Start a session

1. Open **voxforge-gui.exe**. Choose your microphone under **Input source** and headphones under **Send output to**. Choose **Demo voice** to audition the cast without a microphone.
2. Pick a voice and press **Start live**. Switch voices while speaking. The two meters show the level entering and leaving VoxForge.
3. Leave **Hands-free** selected for ordinary speech or singing. Hold notes on a MIDI controller or the on-screen piano to play the carrier. In **Play notes**, releasing the keys mutes the synthesized voice. **Hands-free** restores continuous sound.
4. Open **Fine tuning** for the voice engine, dry mix, effects, and gain. **Save custom** and **Load custom** use `custom.json` in the working folder. Tab and Enter operate controls, and the sliders accept arrow keys.

## Voice library

| Collection | Factory sounds |
| --- | --- |
| People | Batman, Cowboy, Detective, Elder, Herald, Ringmaster |
| Creatures | Alien, Monster, Deep Monster, Goblin, Wraith, Dragon, Pixie |
| Machines | Robot, Android, Arcade, Mission Control, Synth Choir |
| Studio vocals | Clean, Singing, Vocal Double, Voiceover, Broadcast |

Every factory sound uses a synthetic source. The microphone supplies the changing speech spectrum. Each character has its own combination of carrier, register, resonance, noise and movement. The dry voice starts at zero. Singing and narration follow your pitch. **Fine tuning → Voice engine → Natural vocal** keeps the original voice for a conventionally processed take.

The six **People** presets are live vocoder sketches. They use one pitch-following source with chorus, automatic vibrato and distortion off. Your spoken accent and timing carry through. Convincing character replacement, including a Southern drawl or a trailer narrator's delivery from a neutral read, is a separate performance target under audition.

## Play a MIDI controller

Connect the controller before opening VoxForge or choose it from **MIDI input**. VoxForge selects an available **MPK mini** on launch. The piano highlights held notes, including notes sustained with a pedal. The octave buttons move the on-screen range. Hold a key with the pointer, or Tab to a piano key and hold Space or Enter. Enable **Latch keys** to build a chord one key at a time. Tap again or use **Release keys**. Up to eight notes sound together. The pitch wheel bends two semitones each way.

The default knob assignments use absolute control changes. In **Fine tuning → MIDI knob assignments**, choose **Learn** for a control and turn a physical knob. Move through its current value to pick it up. This prevents a gain jump when switching presets. Learned assignments are stored under `%LOCALAPPDATA%\VoxForge\midi-controls.json`.

| CC | Live control | CC | Live control |
| --- | --- | --- | --- |
| 70 | Formant | 74 | Vibrato |
| 71 | Brightness | 75 | Breath |
| 72 | Drive | 76 | Compression |
| 73 | Chorus | 77 | Output gain |

## Record into another app

1. Choose your physical mic in VoxForge.
2. Click **Record in another app**. With VB-CABLE installed, this selects **CABLE Input** as the playback destination.
3. In the recorder or DAW, select **CABLE Output** as its microphone, arm an audio track, then press **Start live** in VoxForge and record. Use the recorder's headphone monitoring if you want to hear the take.
4. Stop the live session to change devices. **Refresh** updates the audio device lists. Other virtual cables work by selecting their playback side here and their capture side in the recorder.

A Windows virtual cable must already be installed for this workflow. The physical headphone route works independently. [VB-Audio installation and routing guide](https://vb-audio.com/Cable/)

## TouchOSC remote

Open the supplied [VoxForge control surface](assets/VoxForge.touchosc) in TouchOSC. Its four pages cover the full voice library. Each page has preset buttons, a formant/grit XY pad and two level meters.

1. In VoxForge, expand **OSC remote**. Enter the tablet's private IPv4 address and receive port, for example `192.168.1.50:9001`. For a controller on the same PC, use `127.0.0.1:9001`.
2. Click **Connect OSC** and read the listening address shown. In TouchOSC, set its OSC host and send port to that address. Set its receive port to the one entered in VoxForge.
3. Select a sound, then drag horizontally for speaker size and vertically for drive. Start a live audio session for meter feedback. **Disconnect OSC** releases the socket. Each launch starts with OSC off.

| OSC address | Payload |
| --- | --- |
| `/voxforge/preset/<preset-name>` | Float 1 on press, 0 on release |
| `/voxforge/xy` | Two floats from 0 to 1, formant then drive |
| `/voxforge/meter/input`, `/voxforge/meter/output` | Returned linear peak levels from 0 to 1, up to 10 updates per second |

Use a trusted private network for tablet control. VoxForge accepts messages from the configured controller IP and supports immediate OSC bundles. UDP carries controls and meter values. Microphone audio follows the selected audio device. [TouchOSC connection settings](https://hexler.net/touchosc/manual/connections-osc)

## Accessibility

The studio targets the applicable WCAG 2.2 AA criteria for desktop software. AccessKit exposes the interface to Windows UI Automation. Use Tab and Shift+Tab to navigate, Enter or Space to activate controls, and the arrow keys to adjust sliders. Ctrl+plus and Ctrl+minus change the interface scale. At narrow widths the session stacks vertically. The demo reads “Check one, two. This is my voice in Vox Forge. From a robot to a radio voice. Testing, one, two.”

Developers can run `tools/AccessibilityAudit` with .NET 8 for a read-only Axe.Windows scan of an existing studio process. Pass the process ID as its only argument. The audit checks for the actual transport before accepting a result. The verification report records the screens, tools and checks performed. [W3C WCAG2ICT guidance](https://www.w3.org/TR/wcag2ict-22/) · [Windows accessibility tooling](https://accessibilityinsights.io/docs/windows/overview/)

## Build and process files

From the repository root with Rust and the Windows C++ build tools installed:

```powershell
cargo build --release --workspace
cargo run -p voxforge-gui --release
cargo run -p voxforge-cli -- --list-presets
```

The executables are in `target\release`. For a mono or stereo 16-bit PCM WAV named `in.wav`, run either command:

```powershell
cargo run -p voxforge-cli -- --preset cowboy --input in.wav --output out.wav
cargo run -p voxforge-cli -- --preset-file presets/cowboy.json --input in.wav --output out.wav
```

The factory JSON files in [presets](presets/) are also compiled into the app. Older custom files load with compatible defaults. Live and file processing share the same processor. WAV renders compensate for its spectral analysis window and preserve the input length.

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

## Release status

Windows beta. Device buffering affects live latency. See the [verification notes](docs/verification/) for tested routes, controller behavior, and the limits of the listening checks.
