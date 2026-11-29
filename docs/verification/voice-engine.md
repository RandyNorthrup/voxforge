# Voice engine verification, 0.2.0

Measured on Windows 11 x64 with Rust 1.99.1 on 2026-11-29. The recordings
used here are the owner's own voice takes and stay outside the repository.

## What was checked, and what was not

These checks are measurements. Nobody listened critically to the voices as
part of this work. Whether Batman sounds like Batman is a listening
judgment for the performer, and it is the main thing still to confirm.

| Area | Method | Result |
|---|---|---|
| Pitch and formant accuracy | Offline renders of real speech, compared frame by frame with an independent pitch tracker and LPC envelopes | On target, table below |
| Natural voice quality | Periodicity of voiced frames before and after | Preserved, table below |
| Intelligibility | The same recognizer on each take before and after | Summary below |
| Level and clipping | Every factory voice on three takes | No clipped samples |
| Live audio | Demo voice and a physical microphone through the studio into VB-CABLE, captured by a second program | Matches the offline render |
| Live MIDI | Held notes from an Akai MPK mini 3 and the on-screen piano | Sung pitch matches the notes |
| Recording, saved settings, installer | Exercised in the running app and by a silent install and uninstall | Working |
| Automated tests | `cargo test --workspace` | All passing |

## Pitch and formant on real speech

One 16.5 second spoken take, rendered by the release command line. "Pitch"
is the median ratio of output to input pitch over frames where both are
voiced, with the 10th to 90th percentile spread. "Formant" is the frequency
scale that best maps the input's LPC envelope onto the output's.

| Voice | Pitch target | Pitch measured | Spread | Formant target | Formant measured | Periodicity in → out |
|---|---:|---:|---|---:|---:|---|
| deeper-voice | −3.50 st | −3.48 st | −3.60 to −3.28 | ×0.87 | ×0.87 | 0.87 → 0.86 |
| deeper-voice, formant reset to 1 | −3.50 st | −3.47 st | −3.62 to −3.25 | ×1.00 | ×1.00 | 0.87 → 0.86 |
| higher-voice | +5.50 st | +5.54 st | +5.33 to +5.74 | ×1.20 | ×1.20 | 0.87 → 0.89 |
| giant | −7.00 st | −6.86 st | −7.21 to −6.51 | ×0.72 | ×0.73 | 0.87 → 0.83 |
| helium | 0 st | +0.01 st | −0.07 to +0.13 | ×1.55 | ×1.56 | 0.87 → 0.86 |
| batman | −4.50 st, intonation ×0.6 | −3.82 st | −5.31 to −2.77 | ×0.86 | ×0.87 | 0.87 → 0.73 |

Batman and Giant narrow or reshape intonation on purpose, which widens the
spread around the target. Growl lowers periodicity by design.

The second row is the important one: pitch moves by 3.5 semitones while the
vowel resonances stay exactly where they were. A simple speed-change
shifter would move both.

The same take played through a loudspeaker into a room microphone, then
rendered, measured −3.48 semitones and ×0.87 as well. Room sound does not
upset the pitch tracking.

## Intelligibility, level and clipping

Three takes (60 words in total) were transcribed with faster-whisper
`base.en` (CPU, int8, beam 3) before and after each factory voice. Word
edits count insertions, deletions and substitutions against the transcript
of the unprocessed take. The recognizer is a stand-in for a listener. It is
harsher than a person on reverb and extreme pitch.

- Median across the library: 1 word edit in 60.
- Five voices in six score 3 edits or fewer.
- The highest counts are the most extreme characters: Wraith (10), Dragon
  (9) and Deep Monster (8). They combine whisper, an octave layer, heavy
  growl or long reverb.
- Output level stays between −6.3 and +3.7 dB of the input. No render
  contains a clipped sample.

Before the reverb level was balanced against room size, Wraith scored 42
and Cathedral 37. Both were retuned and the reverb send now holds its level
as the room grows.

## Live checks

- **Demo voice to VB-CABLE.** A second program captured `CABLE Output`
  while voices were switched in the studio. No gaps were counted.
- **Physical microphone.** A voice take was played through a loudspeaker
  into a TASCAM USB microphone, through the studio (Deeper Voice) into
  VB-CABLE. Aligned against a direct recording of the same microphone, the
  live output measured −3.51 semitones and ×0.87, the same as the offline
  render.
- **MIDI keyboard.** With an Akai MPK mini 3 selected, held notes pulled the
  voice to 130.8 Hz (C3) and 440 Hz (A4) in the capture. The on-screen A3
  key produced 219 to 220 Hz with under half a semitone of spread.
- **Recording.** A take recorded in the studio was written to
  `Music\VoxForge` and read back as valid 48 kHz mono PCM.

## Delay

| Path on the test machine | Measured |
|---|---:|
| Voice engine, transformed voices at 48 kHz | 21 to 41 ms, shown in the studio |
| Voice engine, natural voices | 0 ms |
| Playback reserve in the studio | 23 to 34 ms, shown in the studio |
| TASCAM microphone to `CABLE Output`, Clean | about 123 ms |
| TASCAM microphone to `CABLE Output`, Deeper Voice | about 167 ms |

The last two rows include Windows shared-mode capture and playback buffers
and VB-CABLE's own buffering, which account for most of the total. They
were read from capture timestamps of two devices and are good to about
10 ms. Monitoring on headphones does not pass through the cable and is
shorter, and was not measured.

## Red drills

Each defect below was injected alone, the named test failed, the file was
restored byte for byte and the test passed again.

| Injected defect | Test that failed |
|---|---|
| Transformer ignores the formant setting | `formant_moves_without_moving_the_pitch` |
| Transformer ignores the pitch setting | `pitch_moves_without_moving_the_vowel` |
| Batman switched back to a synthesizer engine | `people_and_creatures_transform_the_real_voice` |
| A played note turns on the key gate (the old silent-voice bug) | `playing_a_note_never_turns_on_the_key_gate` |
| Every control change restarts the voice crossfade (the old knob glitch) | `turning_a_control_does_not_interrupt_the_audio` |
| A failed MIDI scan forgets the chosen controller | `a_failed_scan_keeps_the_remembered_controller` |
| Out-of-range values in a voice file are accepted | `rejects_every_control_outside_its_range_and_non_finite_values` |

The fifth drill first survived, because the test only looked for sample
jumps. The test now compares against an untouched copy of the same voice.

## Independent review

Two read-only review passes by Grok (xAI), one over the DSP and one over
the studio code, ran against the 0.2.0 branch. The DSP pass confirmed the
pitch-mark ring and the pitch analysis stay in bounds at every supported
rate and raised three issues. The studio pass raised seven. All ten were
fixed with tests where the behavior is testable: saved devices and MIDI
ports surviving an unplug, a leaked demo thread on a failed start, recorder
start and stop races, stale pad assignments, an alignment search that could
read past written audio at high sample rates, a panic path for unsupported
sample rates, and the key gate after a reset.

## Not verified

- Critical listening to any voice.
- Whether a pad or program change from the MPK mini selects a voice. That
  path is covered by tests only. Notes from the hardware were observed.
- TouchOSC on a physical tablet. The OSC socket is covered by a loopback
  test, and the layout file is generated from the voice files.
- Other microphones, Bluetooth headsets, sample rates above 48 kHz on real
  devices, and Windows 10.
- A screen-reader walkthrough. Control names, states, sizes and contrast are
  asserted against the AccessKit tree in tests.
