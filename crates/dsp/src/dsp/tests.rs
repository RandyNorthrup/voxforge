use super::*;
use crate::preset::Category;
use crate::psola::tests::{fundamental, vowel};
use crate::render::render;

const RATE: f32 = 48_000.0;
const DEMO_RATE: f32 = 24_000.0;

fn voice(name: &str) -> Preset {
    Preset::by_name(name).unwrap_or_else(|| panic!("factory voice {name}"))
}

fn sine_block(length: usize, hz: f32, rate: f32) -> Vec<f32> {
    (0..length)
        .map(|i| (TAU * hz * real(i) / rate).sin() * 0.5)
        .collect()
}

/// Shared factory demo, a dry mono spoken phrase sampled at 24 kHz.
fn phrase() -> Vec<f32> {
    include_bytes!("../../../../assets/demo-24k.pcm")
        .as_chunks::<2>()
        .0
        .iter()
        .take(72_000)
        .map(|&pcm| f32::from(i16::from_le_bytes(pcm)) / 32_768.0)
        .collect()
}

fn run(preset: &Preset, input: &[f32], rate: f32, block: usize) -> Vec<f32> {
    let mut processor = Vocoder::new(rate);
    let mut output = vec![0.0; input.len()];
    for (dry, wet) in input.chunks(block).zip(output.chunks_mut(block)) {
        processor.process_block(dry, wet, preset, rate);
    }
    output
}

fn energy(samples: &[f32]) -> f32 {
    samples.iter().map(|x| x * x).sum()
}

fn level_db(samples: &[f32]) -> f32 {
    10.0 * (energy(samples) / real(samples.len()))
        .max(f32::MIN_POSITIVE)
        .log10()
}

fn similarity(a: &[f32], b: &[f32]) -> f32 {
    let denominator = (energy(a) * energy(b)).sqrt().max(f32::MIN_POSITIVE);
    a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() / denominator
}

fn tone_strength(samples: &[f32], hz: f32, rate: f32) -> f32 {
    let step = TAU * hz / rate;
    let (mut re, mut im) = (0.0_f32, 0.0_f32);
    for (i, &x) in samples.iter().enumerate() {
        re += x * (step * real(i)).cos();
        im += x * (step * real(i)).sin();
    }
    re.hypot(im)
}

#[test]
fn silence_in_gives_silence_out_for_every_voice() {
    let input = vec![0.0; 9600];
    for preset in Preset::all() {
        let output = run(preset, &input, RATE, 256);
        assert!(
            output.iter().all(|s| s.abs() < 1e-4),
            "{} makes sound with no input",
            preset.name
        );
    }
}

#[test]
fn non_finite_input_is_muted_not_propagated() {
    let mut input = sine_block(4800, 180.0, RATE);
    input[100] = f32::NAN;
    input[200] = f32::INFINITY;
    input[300] = f32::NEG_INFINITY;
    for preset in Preset::all() {
        let output = run(preset, &input, RATE, 480);
        assert!(
            output.iter().all(|s| s.is_finite() && s.abs() <= 1.0),
            "{} passed a non-finite or out-of-range sample",
            preset.name
        );
    }
}

#[test]
#[should_panic(expected = "input/output length mismatch")]
fn mismatched_block_lengths_panic() {
    let mut processor = Vocoder::new(RATE);
    processor.process_block(&[0.0; 10], &mut [0.0; 9], &Preset::neutral(), RATE);
}

#[test]
fn every_voice_speaks_at_a_usable_level_without_clipping() {
    let phrase = phrase();
    for preset in Preset::all() {
        let output = run(preset, &phrase, DEMO_RATE, 240);
        let change = level_db(&output[12_000..]) - level_db(&phrase[12_000..]);
        assert!(
            (-9.0..=7.0).contains(&change),
            "{} changes the speech level by {change} dB",
            preset.name
        );
        let peak = output.iter().fold(0.0_f32, |a, x| a.max(x.abs()));
        assert!(peak <= 1.0, "{} peaks at {peak}", preset.name);
    }
}

#[test]
fn block_size_does_not_change_the_result() {
    let phrase = &phrase()[..24_000];
    for name in [
        "batman",
        "robot",
        "wraith",
        "synth-choir",
        "stadium",
        "hard-tune",
    ] {
        let preset = voice(name);
        let whole = run(&preset, phrase, DEMO_RATE, phrase.len());
        for block in [1, 64, 191, 480] {
            let pieces = run(&preset, phrase, DEMO_RATE, block);
            assert!(
                whole
                    .iter()
                    .zip(&pieces)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{name} differs between one block and blocks of {block}"
            );
        }
    }
}

#[test]
fn a_dry_mix_of_one_returns_the_input_after_the_stated_latency() {
    // Mid-band tones sit far above the subsonic filter ahead of the dry path.
    let input: Vec<f32> = sine_block(36_000, 800.0, DEMO_RATE)
        .into_iter()
        .zip(sine_block(36_000, 1900.0, DEMO_RATE))
        .map(|(a, b)| 0.4 * (a + b))
        .collect();
    for engine in Engine::ALL {
        for formant in [0.7, 1.0, 1.6] {
            let preset = Preset {
                engine,
                formant,
                dry_mix: 1.0,
                ..Preset::neutral()
            };
            let delay = Vocoder::latency_frames(&preset, DEMO_RATE);
            let output = run(&preset, &input, DEMO_RATE, 256);
            let worst = (0..input.len() - delay)
                .map(|i| (output[i + delay] - input[i]).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                worst < 0.02,
                "{engine:?} at formant {formant} is not aligned to {delay} frames ({worst})"
            );
            assert!(
                delay <= index(DEMO_RATE * 0.055),
                "{engine:?} at formant {formant} adds {delay} frames"
            );
        }
    }
    assert_eq!(Vocoder::latency_frames(&voice("clean"), RATE), 0);
}

#[test]
fn file_renders_keep_the_recording_on_its_timeline() {
    for name in ["clean", "robot", "deeper-voice"] {
        let preset = Preset {
            dry_mix: 1.0,
            compression: 0.0,
            ..voice(name)
        };
        for size in [1, 17, 1024, 9600] {
            let mut dry = vec![0.0; size];
            dry[size - 1] = -0.5;
            dry[0] = 0.25;
            let last = dry[size - 1];
            let wet = render(&dry, &preset, RATE, Input::default(), PlayedKeys::default());
            assert_eq!(wet.len(), size);
            assert!(
                (wet[0] - 0.25 * preset.output_gain).abs() < 0.03
                    && (wet[size - 1] - last * preset.output_gain).abs() < 0.06,
                "{name} moved a {size}-frame recording: {} and {}",
                wet[0],
                wet[size - 1]
            );
        }
    }
}

#[test]
fn natural_voices_follow_the_performer_and_synth_voices_replace_them() {
    let phrase = phrase();
    let inverted: Vec<f32> = phrase.iter().map(|x| -x).collect();
    for preset in Preset::all() {
        let wet = run(preset, &phrase, DEMO_RATE, 240);
        let flipped = run(preset, &inverted, DEMO_RATE, 240);
        if preset.keeps_natural_voice() {
            if preset.breath > 0.5 || preset.growl > 0.6 {
                // A whisper is rebuilt from breath noise, and heavy gravel
                // scatters the pulses at random, both by design.
                continue;
            }
            // The performer waveform carries through, so flipping the
            // microphone polarity flips the output. Whisper and growl add
            // noise that does not follow, which lowers the agreement.
            let agreement = similarity(&wet[12_000..], &flipped[12_000..]);
            assert!(
                agreement < -0.3,
                "{} does not carry the performer waveform ({agreement})",
                preset.name
            );
        } else {
            assert!(
                wet.iter().zip(&flipped).all(|(a, b)| (a - b).abs() < 1e-5),
                "{} leaks the original mic waveform",
                preset.name
            );
        }
    }
}

/// Coarse description of a voice: band levels, loudness range and pitch.
fn signature(preset: &Preset, phrase: &[f32]) -> Vec<f32> {
    let wet = run(preset, phrase, DEMO_RATE, 240);
    let tail = &wet[12_000..];
    let mut marks: Vec<f32> = [150.0, 300.0, 600.0, 1200.0, 2400.0, 4800.0, 9000.0]
        .windows(2)
        .map(|edge| {
            let mut power = 0.0;
            let mut hz = edge[0];
            while hz < edge[1] {
                power += tone_strength(&tail[..24_000], hz, DEMO_RATE).powi(2);
                hz *= 1.06;
            }
            10.0 * power.max(f32::MIN_POSITIVE).log10()
        })
        .collect();
    let mean = marks.iter().sum::<f32>() / real(marks.len());
    for mark in &mut marks {
        *mark -= mean;
    }
    // Short-term loudness range separates leveled and reverberant voices.
    let frames: Vec<f32> = tail.chunks(1200).map(level_db).collect();
    let loud = frames.iter().fold(f32::MIN, |a, &b| a.max(b));
    let quiet = frames.iter().fold(f32::MAX, |a, &b| a.min(b));
    marks.push((loud - quiet.max(loud - 60.0)) * 0.5);
    // The zero-crossing rate follows pitch and brightness together.
    let crossings = tail
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count();
    marks.push(real(crossings) * DEMO_RATE / real(tail.len()) / 100.0);
    marks
}

#[test]
fn no_two_voices_sound_alike_on_the_same_spoken_phrase() {
    let phrase = phrase();
    let voices: Vec<(&str, Vec<f32>)> = Preset::all()
        .iter()
        .map(|p| (p.name.as_str(), signature(p, &phrase)))
        .collect();
    for (i, (name, a)) in voices.iter().enumerate() {
        for (other, b) in &voices[..i] {
            let distance = a
                .iter()
                .zip(b)
                .map(|(x, y)| (x - y).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                distance > 1.0,
                "{name} and {other} are nearly the same sound ({distance})"
            );
        }
    }
}

#[test]
fn character_voices_shift_the_performer_pitch_by_their_setting() {
    // A steady sung vowel, so the output pitch is easy to read back.
    let input = vowel(72_000, |_| 132.0);
    let mut checked = 0;
    for preset in Preset::all() {
        let simple = preset.engine == Engine::Morph
            && preset.texture == Texture::Solo
            && preset.tune <= 0.0
            && preset.breath < 0.5
            && preset.vibrato <= 0.0
            && preset.ring <= 0.0;
        if !simple {
            continue;
        }
        // Space and grit would blur the reading. The pitch engine is the same.
        let plain = Preset {
            growl: 0.0,
            breath: 0.0,
            reverb: 0.0,
            echo: 0.0,
            chorus: 0.0,
            ..preset.clone()
        };
        let output = run(&plain, &input, RATE, 256);
        let measured = fundamental(&output[36_000..]);
        let wanted = 132.0 * (preset.pitch / SEMITONES_PER_OCTAVE).exp2();
        assert!(
            (measured / wanted - 1.0).abs() < 0.02,
            "{} sings {measured} Hz for a {wanted} Hz target",
            preset.name
        );
        checked += 1;
    }
    assert!(checked > 0, "no character voice was measured");
}

#[test]
fn held_notes_play_every_engine_and_release_follows_the_gate_setting() {
    let input = vowel(48_000, |t| 118.0 + 20.0 * t);
    for name in ["robot", "synth-choir", "deeper-voice", "hard-tune"] {
        let preset = Preset {
            reverb: 0.0,
            echo: 0.0,
            chorus: 0.0,
            vibrato: 0.0,
            texture: Texture::Solo,
            pitch: 0.0,
            ..voice(name)
        };
        let mut keys = PlayedKeys::default();
        keys.notes[0] = (57, 110);
        keys.notes[1] = (64, 106);
        let mut processor = Vocoder::new(RATE);
        processor.set_keys(keys);
        let mut wet = vec![0.0; input.len()];
        processor.process_block(&input, &mut wet, &preset, RATE);
        for hz in [220.0, 329.63] {
            assert!(
                tone_strength(&wet[24_000..], hz, RATE)
                    > 5.0 * tone_strength(&wet[24_000..], hz + 14.0, RATE),
                "{name}: played chord is missing {hz} Hz"
            );
        }
        keys.bend = 8191;
        processor.set_keys(keys);
        processor.process_block(&input, &mut wet, &preset, RATE);
        assert!(
            tone_strength(&wet[24_000..], 246.94, RATE)
                > 5.0 * tone_strength(&wet[24_000..], 220.0, RATE),
            "{name}: pitch wheel must bend a held note by two semitones"
        );
        // Releasing every key returns to the performer pitch.
        processor.set_keys(PlayedKeys::default());
        processor.process_block(&input, &mut wet, &preset, RATE);
        assert!(
            energy(&wet[24_000..]) > 1.0,
            "{name}: releasing the keys must not silence the voice"
        );
        // With the key gate on, no keys means no sound.
        processor.set_keys(PlayedKeys {
            gate: true,
            ..PlayedKeys::default()
        });
        processor.process_block(&input, &mut wet, &preset, RATE);
        assert!(
            energy(&wet[24_000..]) < 1e-8,
            "{name}: the key gate must mute the voice between notes"
        );
    }
}

#[test]
fn studio_vocals_keep_the_performed_note() {
    for hz in [220.0, 330.0] {
        let input = sine_block(24_000, hz, RATE);
        for name in ["clean", "singing", "vocal-double", "voiceover", "broadcast"] {
            let wet = run(&voice(name), &input, RATE, 192);
            let tail = &wet[9600..];
            let fundamental = tone_strength(tail, hz, RATE);
            for off in [hz - 10.0, hz + 10.0, hz * 0.5] {
                assert!(
                    fundamental > 4.0 * tone_strength(tail, off, RATE),
                    "{name} changed the sung note at {hz} Hz"
                );
            }
        }
    }
}

#[test]
fn voiceover_levels_loud_speech_more_than_quiet_speech() {
    let soft: Vec<f32> = sine_block(19_200, 220.0, RATE)
        .into_iter()
        .map(|x| x * 0.15)
        .collect();
    let loud: Vec<f32> = soft.iter().map(|x| x * 10.0).collect();
    let quiet_out = run(&voice("voiceover"), &soft, RATE, 192);
    let loud_out = run(&voice("voiceover"), &loud, RATE, 192);
    let ratio = (energy(&loud_out[9600..]) / energy(&quiet_out[9600..])).sqrt();
    assert!(
        (2.0..8.0).contains(&ratio),
        "10:1 input produced {ratio}:1 output"
    );
}

#[test]
fn microphone_gain_and_gate_apply_before_the_voice() {
    let preset = voice("clean");
    let quiet: Vec<f32> = sine_block(48_000, 200.0, RATE)
        .into_iter()
        .map(|x| x * 0.004)
        .collect();
    let render_with = |input: Input| {
        let mut processor = Vocoder::new(RATE);
        processor.set_input(input);
        let mut out = vec![0.0; quiet.len()];
        processor.process_block(&quiet, &mut out, &preset, RATE);
        energy(&out[36_000..])
    };
    let open = render_with(Input::default());
    let gated = render_with(Input {
        gain: 1.0,
        gate: 0.02,
    });
    let boosted = render_with(Input {
        gain: 4.0,
        gate: 0.0,
    });
    assert!(gated < open * 1e-3, "the gate must mute room noise");
    assert!(
        (boosted / open).sqrt() > 3.0,
        "input gain must raise the microphone level"
    );
}

#[test]
fn switching_rates_rebuilds_the_processor_and_keeps_held_keys() {
    let preset = voice("robot");
    let mut processor = Vocoder::new(RATE);
    let mut keys = PlayedKeys::default();
    keys.notes[0] = (69, 100);
    processor.set_keys(keys);
    let input = sine_block(44_100, 150.0, 44_100.0);
    let mut output = vec![0.0; input.len()];
    processor.process_block(&input, &mut output, &preset, 44_100.0);
    assert!(
        tone_strength(&output[22_050..], 440.0, 44_100.0)
            > 5.0 * tone_strength(&output[22_050..], 110.0, 44_100.0),
        "the held A4 must survive a sample-rate change"
    );
}

#[test]
fn an_unsupported_rate_gives_silence_and_leaves_the_processor_usable() {
    let preset = voice("deeper-voice");
    let input = sine_block(4800, 150.0, RATE);
    let mut processor = Vocoder::new(RATE);
    let mut output = vec![0.5; input.len()];
    for bad in [f32::NAN, f32::INFINITY, -48_000.0, 0.0, 4000.0, 1.0e7] {
        processor.process_block(&input, &mut output, &preset, bad);
        assert!(
            output.iter().all(|x| x.to_bits() == 0.0_f32.to_bits()),
            "rate {bad} must be muted"
        );
        output.fill(0.5);
    }
    let mut heard = vec![0.0; 48_000];
    processor.process_block(&sine_block(48_000, 150.0, RATE), &mut heard, &preset, RATE);
    assert!(
        energy(&heard[24_000..]) > 1.0,
        "the processor must keep working"
    );
}

#[test]
fn reset_settles_the_key_gate() {
    let preset = voice("robot");
    let input = sine_block(4800, 150.0, RATE);
    let mut output = vec![0.0; input.len()];
    let mut processor = Vocoder::new(RATE);
    processor.set_keys(PlayedKeys {
        gate: true,
        ..PlayedKeys::default()
    });
    // One short block leaves the gate part of the way closed.
    processor.process_block(&input[..64], &mut output[..64], &preset, RATE);
    processor.reset();
    processor.set_keys(PlayedKeys::default());
    processor.reset();
    processor.process_block(&input, &mut output, &preset, RATE);
    let mut fresh = Vocoder::new(RATE);
    let mut expected = vec![0.0; input.len()];
    fresh.process_block(&input, &mut expected, &preset, RATE);
    assert!(
        output
            .iter()
            .zip(&expected)
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        "a reset processor must sound like a new one"
    );
}

#[test]
fn every_voice_runs_at_common_device_rates() {
    for rate in [16_000.0, 22_050.0, 44_100.0, 96_000.0, 192_000.0] {
        let input = sine_block(index(rate * 0.2), 170.0, rate);
        for preset in Preset::all() {
            let output = run(preset, &input, rate, 512);
            assert!(
                output.iter().all(|s| s.is_finite() && s.abs() <= 1.0),
                "{} failed at {rate} Hz",
                preset.name
            );
        }
    }
}

#[test]
fn a_ten_millisecond_block_stays_inside_its_real_time_budget() {
    // Unoptimized test builds run several times slower than a release build,
    // so the bound is five times the block length.
    let input = sine_block(480, 150.0, RATE);
    for preset in Preset::all() {
        let mut processor = Vocoder::new(RATE);
        let mut output = vec![0.0; input.len()];
        for _ in 0..20 {
            processor.process_block(&input, &mut output, preset, RATE);
        }
        let start = std::time::Instant::now();
        for _ in 0..10 {
            processor.process_block(&input, &mut output, preset, RATE);
        }
        let per_block = start.elapsed() / 10;
        assert!(
            per_block.as_millis() < 50,
            "{}: a 10 ms block took {per_block:?}",
            preset.name
        );
    }
}

/// Deterministic pseudo-random numbers for the stress test.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.roll() % u64::try_from(limit).expect("small limit")).expect("small")
    }

    fn unit(&mut self) -> f32 {
        real(self.below(10_001)) / 10_000.0
    }
}

#[test]
fn random_voices_controls_keys_and_block_sizes_never_break_the_audio() {
    let voices = Preset::all();
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    for rate in [16_000.0, 44_100.0, 48_000.0] {
        let mut processor = Vocoder::new(rate);
        let mut phase = 0.0_f32;
        for step in 0..500 {
            let mut preset = voices[dice.below(voices.len())].clone();
            // Move a few controls anywhere inside their ranges, as a hand on
            // a knob or a slider would.
            for _ in 0..dice.below(6) {
                let param = crate::param::Param::ALL[dice.below(crate::param::Param::ALL.len())];
                param.set_normalized(&mut preset, dice.unit());
            }
            preset.engine = Engine::ALL[dice.below(Engine::ALL.len())];
            crate::validate(&preset).expect("controls stay inside their ranges");
            let mut keys = PlayedKeys {
                gate: dice.below(4) == 0,
                bend: i16::try_from(dice.below(16_384)).expect("14 bits") - 8192,
                ..PlayedKeys::default()
            };
            for slot in keys.notes.iter_mut().take(dice.below(POLYPHONY + 1)) {
                *slot = (
                    u8::try_from(dice.below(128)).expect("note"),
                    u8::try_from(dice.below(128)).expect("velocity"),
                );
            }
            processor.set_keys(keys);
            processor.set_input(Input {
                gain: 4.0 * dice.unit(),
                gate: 0.05 * dice.unit(),
            });
            // Voiced sound, noise, silence and overloads in turn.
            let kind = dice.below(5);
            let hz = 70.0 + 500.0 * dice.unit();
            let input: Vec<f32> = (0..=dice.below(700))
                .map(|_| {
                    phase = (phase + hz / rate).fract();
                    match kind {
                        0 => 0.0,
                        1 => 0.6 * (dice.unit() - 0.5),
                        2 => 3.0 * (TAU * phase).sin(),
                        _ => 0.4 * (TAU * phase).sin() + 0.2 * (2.0 * TAU * phase).sin(),
                    }
                })
                .collect();
            let mut output = vec![0.0; input.len()];
            processor.process_block(&input, &mut output, &preset, rate);
            assert!(
                output.iter().all(|x| x.is_finite() && x.abs() <= 1.0),
                "step {step} at {rate} Hz with {} produced a bad sample",
                preset.name
            );
            if dice.below(40) == 0 {
                processor.reset();
            }
        }
    }
}

#[test]
fn library_sections_keep_their_engine_families() {
    for preset in Preset::all() {
        match preset.category {
            Category::People | Category::Creatures => assert_eq!(preset.engine, Engine::Morph),
            Category::Machines | Category::Scenes | Category::Studio | Category::Custom => {}
        }
    }
}
