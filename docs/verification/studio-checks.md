# Windows studio verification

## M4 voice quality at 7e5b863

The release CLI rendered all 23 presets against 14 full-length local voice takes. All 322 files retained the input frame count and sample rate, had measurable output and contained zero hard-clipped PCM samples. Three nine-second excerpts also went through the same offline English recognizer before and after processing (faster-whisper base.en, CPU int8, beam size 3). The unprocessed transcripts contained 73 words combined. Word edit counts include insertions, substitutions and deletions relative to those transcripts. They measure recognizer agreement on this corpus; the performer judges the sound and character likeness.

| Sound | Earlier filter bank, word edits | Shipped spectral engine, word edits |
| --- | ---: | ---: |
| cowboy | 52 | 8 |
| batman | 59 | 7 |
| deep-monster | 72 | 3 |
| robot | 72 | 5 |
| wraith | 70 | 4 |
| singing | 37 | 10 |
| voiceover | 48 | 1 |
| broadcast | 71 | 6 |


Across all factory sounds, switching the polarity of the microphone waveform produced the same resynthesized output within the regression tolerance. The dry-speech and pairwise-render tests independently check signal separation and usable output energy. The analysis window is 1,024 samples at 48 kHz, or 21.3 ms of algorithmic delay. WAV files compensate for that delay. Physical microphone-to-headphone latency depends on the devices and their buffers and remains unmeasured. No original takes, transcripts, or derived auditions are included in the source tree or distribution archive.

## Live audio and MIDI

- A Windows GUI session opened the MPK mini 3 and showed C4 in the held-note display. A separate WASAPI recording process captured 192,000 stereo frames from CABLE Output during demo playback. Its strongest spectral bin was 111.33 Hz for Robot's 110 Hz carrier.
- A second hardware-path check sent a generated source into the Steam Streaming Microphone playback endpoint. The studio captured from its 44.1 kHz microphone side and rendered to VB-CABLE at 48 kHz. The independent client captured 304,320 frames, with the 110 Hz carrier over five orders of magnitude stronger in power than the 217 Hz test tone. These Windows route checks preceded the final spectral retuning. The final callback path was re-exercised offline with a right-channel source, a played A4, mismatched rates and release to silence.
- DSP and control tests cover two-note synthesis, bend on a held chord, note-on with zero velocity, overlapping MIDI channels, pedal sustain, on-screen key-release isolation and knob pickup. Absolute physical CC numbers depend on the controller program. The MIDI Learn panel allows reassignment.
- An actual loopback UDP sender selected Cowboy, set the formant/grit XY values and captured both returned meter messages. An invalid XY value left the preset intact. The packaged TouchOSC archive contains four pages and addresses for all 23 presets. A physical tablet session remains untested.

## Native accessibility

The product target is the applicable WCAG 2.2 AA criteria interpreted through [WCAG2ICT](https://www.w3.org/TR/wcag2ict-22/). The headless Rust test exercises the real studio widgets at 340 and 1030 logical pixels, including target bounds, control names and labels, screen-reader invocation, piano release, tuning sliders and voice selection. Palette tests use linearized sRGB relative luminance with 4.5:1 text and 3:1 control-boundary thresholds.

Earlier interactive inspection confirmed visible focus, Tab/Enter selection of Alien, a stacked layout at enlarged text, start/stop and cable setup. The final native scans used the production drawing code in an isolated, non-input Windows desktop with audio/MIDI discovery disabled. Expanded-state fixtures opened the standard panels. The audit targets the studio window handle and requires its transport to be discoverable through Windows UI Automation. It uses Microsoft Axe.Windows 2.4.2 with screenshot output disabled.

| Layout | UIA buttons | Axe.Windows errors |
| --- | ---: | ---: |
| Wide | 46 | 0 |
| Expanded | 58 | 0 |
| Narrow | 34 | 0 |


These results cover the named states. A full assistive-technology and performer review remains open. Developers can audit another running state using the read-only tool under `tools/AccessibilityAudit`. Microsoft documents the [native scan API](https://github.com/microsoft/axe-windows/blob/main/docs/AutomationReference.md).

## Build and regression gates

Windows x64, Rust/Cargo 1.99.1. All 32 workspace tests passed, including five CLI, nineteen DSP and eight GUI tests. Five isolated defect injections produced the intended failure followed by restored green. The drills covered microphone leakage, clock conversion, pitch bend, OSC XY mapping and assistive piano activation. [Test output](studio-tests.txt) · [Drill results](studio-drills.txt)

Formatting, strict Clippy, release build, cargo audit, cargo deny, cargo machete and the gitleaks directory scan passed. Cargo audit reported four pre-existing unmaintained transitive dependencies. Cargo deny reported duplicate-version warnings. The pinned development-only Axe.Windows project built successfully, and NuGet reported zero known vulnerable packages in its dependency graph.


## Human characters after the M4 listening correction

All six factory People presets render identically to their corresponding single, pitch-following glottal source with dry mix, extra oscillators, automatic vibrato, drive and chorus off. The new render regression failed on the former Batman preset. Reintroducing a sub-octave in a disposable copy also triggered the intended failure, and restoring the exact file returned it to green. All 33 workspace tests passed. [Drill record](character-effects-drill.txt)

A separate on-device voice-design audition used one complete ten-word question transcribed from the owner's recording. Four independent dry readings used different acting directions. Each stem is the model's 24 kHz mono output. The listening reel presents the original followed by four unlabeled takes separated by silence. An offline recognizer returned the same ten words for all four. None of the generated stems hard-clipped. The owner's words, recording, listening key and audition files remain local.

| Intended reading | Dry duration |
| --- | ---: |
| Movie Announcer | 4.00 s |
| Cowboy | 3.04 s |
| Ring Announcer | 3.28 s |
| Batman | 4.40 s |

The audition used Qwen3-TTS VoiceDesign 1.7B with a local C++ CPU runner. It takes text and an acting direction, regenerates the line and determines its own delivery. No actor reference recordings were used. The runner and weights are audition tooling, outside the application package. Timing varies with CPU load. The measured full renders took several seconds per line after transcription. The results establish artifact generation and word preservation. Character recognition, acceptability of the accent and cadence, and live actor-replacement latency are open.

[Qwen VoiceDesign model](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign) · [Audition weights revision](https://huggingface.co/Serveurperso/Qwen3-TTS-GGUF/tree/b7ee2e8c7459c3bea99da23e3d178125a7d1713c) · [C++ runner revision](https://github.com/wOo00w/qwentts_server/tree/3f7951bd963a4ab2b1df7e57cc2be4b432a2ebb7)
