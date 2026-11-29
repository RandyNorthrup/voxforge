<div align="center">

<img src="assets/banner.svg" alt="VoxForge banner" width="900">

# VoxForge

A live voice changer for Windows. Speak into your microphone and come out as Batman, a cowboy, a ring announcer, a dragon or a robot, with studio vocals, effects, MIDI control and recording built in. All audio stays on your PC.

[![Build](https://img.shields.io/github/actions/workflow/status/RandyNorthrup/voxforge/ci.yml?branch=main&label=build)](https://github.com/RandyNorthrup/voxforge/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/RandyNorthrup/voxforge)](https://github.com/RandyNorthrup/voxforge/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/RandyNorthrup/voxforge/total)](https://github.com/RandyNorthrup/voxforge/releases)
[![Stars](https://img.shields.io/github/stars/RandyNorthrup/voxforge)](https://github.com/RandyNorthrup/voxforge/stargazers)
[![License](https://img.shields.io/github/license/RandyNorthrup/voxforge)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20and%2011-blue)

</div>

## Install

1. Download **VoxForge-Setup-x.y.z.exe** from the [latest release](https://github.com/RandyNorthrup/voxforge/releases/latest).
2. Run it. It installs for your user account and needs no administrator rights.
3. Open **VoxForge** from the Start menu.

The installer is not code-signed yet. If Windows SmartScreen appears, choose **More info**, then **Run anyway**. Each release lists SHA-256 checksums in `SHA256SUMS.txt`.

Prefer no installer? Download **VoxForge-x.y.z-windows-x64.zip** from the same page, unzip it anywhere and run `voxforge-gui.exe`. To remove VoxForge, use **Settings → Apps → Installed apps**, or delete the unzipped folder.

## Quick start

1. Under **Input source**, choose your microphone. Under **Send output to**, choose your headphones. No microphone handy? Choose **Demo voice**.
2. Pick a voice from the library and press **Start live**. Switch voices while you talk.
3. Wear headphones. Speakers feed the changed voice back into the microphone.
4. If the room is noisy, turn on **Noise gate**. Use **Bypass** to compare with your own voice.

Your devices, voice and microphone settings are remembered for next time.

## Use it in Discord, OBS, Zoom and games

Other apps hear VoxForge through a virtual audio cable. [VB-CABLE](https://vb-audio.com/Cable/) is free and works well.

1. Install VB-CABLE and restart VoxForge.
2. Click **Use in other apps**. VoxForge sends the changed voice to **CABLE Input** and keeps playing it on your headphones under **Also hear it on**.
3. In the other app, choose **CABLE Output** as the microphone.
4. Press **Start live**.

Any virtual cable works the same way: choose its playback side under **Send output to** and its recording side in the other app.

## What a voice is

VoxForge reshapes your own voice as you speak. Each voice combines:

- **Pitch and formant.** Pitch moves the note. Formant changes the apparent size of the speaker without changing the note, which is the difference between a deep voice and a slowed-down tape.
- **Intonation.** Flatten your delivery toward a monotone or exaggerate its rise and fall.
- **Growl and whisper.** Gravel from unsteady vocal pulses, and breath in place of voiced sound.
- **Tone and grit.** Three-band EQ, band limits for phones and radios, drive, bit crush and ring modulation.
- **Space.** Chorus, echo and reverb.

The library is organized as **People**, **Creatures**, **Machines**, **Devices & places** and **Studio vocals**. People and creatures transform your real voice. Machines such as Robot and Talkbox replace it with a synthesizer shaped by your words. Studio vocals include pitch correction, harmony and doubling.

VoxForge changes how you sound. The accent, wording and performance stay yours: the Cowboy voice gives you the dusty tone, and the drawl is up to you.

## Make your own voices

Open **Voice controls**, adjust any slider and type a name next to **Save as**. Saved voices appear under **My voices**. **Export…** writes a voice as a small JSON file you can share, and **Import…** loads one.

Every built-in voice is a JSON file in [`presets/`](presets/). A voice file needs only the settings that differ from neutral:

```json
{
  "name": "radio-villain",
  "title": "Radio Villain",
  "engine": "morph",
  "pitch": -3,
  "formant": 0.9,
  "growl": 0.3,
  "low_cut": 300,
  "high_cut": 3400
}
```

Run `voxforge-cli --list-controls` for every control and its range.

## Keyboard, MIDI and pads

Connect a MIDI keyboard and choose it under **MIDI input**. The on-screen piano works without one.

- **Notes.** Hold notes while you speak and the voice sings them. Hold a chord for harmony. Let go and the voice follows your own pitch again. **Mute between notes** gives classic vocoder playing, where the voice sounds only while a key is held.
- **Pitch wheel.** Bends two semitones each way.
- **Knobs.** CC 70 to 77 control pitch, formant, growl, whisper, drive, echo, reverb and output gain. The mod wheel controls vibrato. Open **MIDI assignments**, choose **Learn** and turn a knob to reassign any control. A knob takes over once it passes the value on screen, so switching voices never causes a jump.
- **Pads and program changes.** Choose **Assign a pad** and strike a pad on MIDI channel 10 to jump to the selected voice. Unassigned program changes step through the library in order.

## Record and convert

- **Record** captures the changed voice to a WAV file in `Music\VoxForge` while a session is live.
- **Convert a file…** applies the selected voice to an existing WAV recording.

The command line does the same for scripts and batch jobs. It is installed next to the app as `voxforge-cli.exe`:

```powershell
voxforge-cli --list-presets --details
voxforge-cli --preset batman --input in.wav --output out.wav
voxforge-cli --preset cowboy --set pitch=-4 --set reverb=0.2 --input in.wav --output out.wav
voxforge-cli --preset-file presets/cowboy.json --input in.wav --output out.wav
voxforge-cli --preset hard-tune --notes 57,64 --gate -45 --input in.wav --output out.wav
```

Input may be mono or stereo, 8 to 32-bit PCM or 32-bit float. The output keeps the input's format and length.

## TouchOSC remote

Open the supplied [control surface](assets/VoxForge.touchosc) in TouchOSC (installed under `extras`). Each library section has a page of voice buttons, a formant and drive pad and two level meters.

1. In VoxForge, expand **OSC remote**. Enter the tablet's private IPv4 address and receive port, for example `192.168.1.50:9001`.
2. Click **Connect OSC** and read the listening address shown. Enter it as the host and send port in TouchOSC.

| OSC address | Payload |
| --- | --- |
| `/voxforge/preset/<voice-name>` | Float 1 selects the voice |
| `/voxforge/param/<control>` | One float from 0 to 1, for example `/voxforge/param/reverb` |
| `/voxforge/xy` | Two floats from 0 to 1: formant, then drive |
| `/voxforge/meter/input`, `/voxforge/meter/output` | Sent back: peak levels from 0 to 1 |

OSC is off until you connect it, and VoxForge accepts messages only from the controller address you entered. Use a trusted private network.

## Latency

The voice transformer adds 20 to 40 ms depending on the voice, shown in the session panel as **voice delay**, plus a 30 ms playback buffer and whatever your audio devices add. Most voices in **Devices & places**, and the Clean, Voiceover, Broadcast and Concert Hall studio vocals, use your natural voice with effects only and add no voice delay.

## Accessibility

Every control has a name and state for screen readers through Windows UI Automation. Tab and Shift+Tab move between controls, Enter or Space activates them and the arrow keys adjust sliders. Ctrl+plus and Ctrl+minus scale the interface, and narrow windows stack into one column. Text and control outlines meet WCAG 2.2 AA contrast.

## Troubleshooting

- **No sound.** Check the two level meters. No input level means the wrong microphone is selected. Input but no output means **Mute between notes** is on with no key held, or the output gain is at zero.
- **Echo or howling.** Use headphones, or turn on **Noise gate**.
- **Clicks or gaps.** The session panel counts short audio gaps. Close CPU-heavy apps, and prefer a wired headset to Bluetooth.
- **The other app hears nothing.** Its microphone must be **CABLE Output**, and VoxForge must be live.
- **Something went wrong.** VoxForge writes unexpected failures to `%LOCALAPPDATA%\VoxForge\crash.log`. Attach it to a [bug report](https://github.com/RandyNorthrup/voxforge/issues).

## Build from source

With [Rust](https://rustup.rs) and the Visual Studio C++ build tools installed:

```powershell
cargo build --release --workspace
cargo run -p voxforge-gui --release
```

The executables are written to `target\release`. Before sending a change, run the same checks as CI:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo audit
cargo deny check
cargo machete
python tools/make_touchosc.py --check
```

```text
crates/dsp    voice engine, effects, voice files, WAV conversion
crates/cli    command line
crates/gui    studio app: audio devices, MIDI, OSC, library
presets/      one JSON file per built-in voice
installer/    Inno Setup script for the Windows installer
tools/        TouchOSC layout generator and accessibility audit
```

Adding a voice means adding one file to `presets/` and running `python tools/make_touchosc.py`. See [`PROJECT_BRIEF.md`](PROJECT_BRIEF.md) for the product contract, [`PLAN.md`](PLAN.md) for the architecture and [`docs/verification`](docs/verification/) for how the voices were measured.

## Security and privacy

No account, no telemetry and no network use unless you connect the OSC remote. See [`SECURITY.md`](SECURITY.md) to report a vulnerability.

## License

MIT. See [`LICENSE`](LICENSE).
