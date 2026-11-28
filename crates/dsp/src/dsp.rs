use std::f32::consts::TAU;

#[path = "pitch.rs"]
mod pitch;
#[path = "spectral.rs"]
mod spectral;

use crate::preset::{Engine, Preset, Texture, Waveform};

const CARRIER_HZ: f32 = 110.0;
const SEMITONES_PER_OCTAVE: f32 = 12.0;
const COMP_ATTACK_SECONDS: f32 = 0.006;
const COMP_RELEASE_SECONDS: f32 = 0.110;
const RUMBLE_HZ: f32 = 78.0;
const PRESENCE_HZ: f32 = 1700.0;
const COMP_THRESHOLD: f32 = 0.16;
const COMP_SLOPE: f32 = 4.0;
const VOICE_VIBRATO_HZ: f32 = 5.2;
const VIBRATO_SPAN: f32 = 0.075;
const NOISE_SEED: u32 = 0x4315_7A31;
const CHORUS_LFO_HZ: f32 = 0.72;
const CHORUS_SECONDS: f32 = 0.017;
const CHORUS_SWEEP_SECONDS: f32 = 0.0036;
const DELAY_CAPACITY: usize = 16384;
const KNEE: f32 = 0.8;
const MAX_DRIVE: f32 = 3.0;

fn smoothing(seconds: f32, rate: f32) -> f32 {
    -(-1.0 / (seconds * rate)).exp_m1()
}

fn follow(level: &mut f32, input: f32, attack: f32, release: f32) {
    let difference = input.abs() - *level;
    *level += difference * if difference > 0.0 { attack } else { release };
}

/// Up to eight simultaneous carrier notes, ordered by MIDI number.
pub const POLYPHONY: usize = 8;
const KEY_RAMP_SECONDS: f32 = 0.004;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayedKeys {
    /// When true, unplayed notes leave the voice silent.
    pub keyboard: bool,
    /// Centered 14-bit MIDI pitch wheel, spanning two semitones either way.
    pub bend: i16,
    /// MIDI note and velocity. Zero velocity marks an unused slot.
    pub notes: [(u8, u8); POLYPHONY],
}

#[derive(Debug, Clone, Copy, Default)]
struct Note {
    number: u8,
    phase: f32,
    hz: f32,
    amplitude: f32,
}

fn oscillator(phase: &mut f32, step: f32, waveform: Waveform) -> f32 {
    *phase = (*phase + step).fract();
    let saw = 2.0 * *phase - 1.0;
    match waveform {
        Waveform::Saw => saw,
        Waveform::Square => saw.signum(),
        Waveform::Triangle => 2.0 * saw.abs() - 1.0,
        Waveform::Pulse => {
            if *phase < 0.24 {
                0.76
            } else {
                -0.24
            }
        }
        Waveform::Glottal => {
            if *phase < 0.4 {
                (std::f32::consts::PI * *phase / 0.4).sin()
            } else if *phase < 0.56 {
                -2.5 * (std::f32::consts::PI * (*phase - 0.4) / 0.16).sin()
            } else {
                0.0
            }
        }
    }
}

/// Shared streaming processor. Filter, envelope and delay state persist across blocks.
#[derive(Debug)]
pub struct Vocoder {
    spectral: spectral::Spectral,
    phase: f32,
    noise: u32,
    vibrato_phase: f32,
    secondary_phase: f32,
    bend_ratio: f32,
    key_level: f32,
    keys: PlayedKeys,
    notes: [Note; POLYPHONY],
    note_count: usize,
    gate: f32,
    pitch: pitch::Pitch,
    lfo: f32,
    delay: Vec<f32>,
    cursor: usize,
    low: f32,
    presence: f32,
    level: f32,
}

impl Vocoder {
    /// Allocate filter and delay storage before audio starts.
    ///
    /// # Panics
    /// Panics for an empty filter bank.
    #[must_use]
    pub fn new(bands: usize) -> Self {
        Self::at_rate(bands, 48_000.0)
    }

    /// Prepare the spectral plan before starting a stream.
    ///
    /// # Panics
    /// Panics when the filter count is zero.
    #[must_use]
    pub fn at_rate(bands: usize, rate: f32) -> Self {
        assert_ne!(bands, 0, "bands must be at least 1");
        Self {
            spectral: spectral::Spectral::new(rate),
            phase: 0.0,
            noise: NOISE_SEED,
            vibrato_phase: 0.0,
            secondary_phase: 0.0,
            bend_ratio: 1.0,
            key_level: 1.0,
            keys: PlayedKeys::default(),
            notes: [Note::default(); POLYPHONY],
            note_count: 0,
            gate: 1.0,
            pitch: pitch::Pitch::default(),
            lfo: 0.0,
            delay: vec![0.0; DELAY_CAPACITY],
            cursor: 0,
            low: 0.0,
            presence: 0.0,
            level: 0.0,
        }
    }

    /// Clear the preceding voice without reallocating the audio buffers.
    pub fn reset(&mut self) {
        self.spectral.reset();
        self.phase = 0.0;
        self.noise = NOISE_SEED;
        self.vibrato_phase = 0.0;
        self.secondary_phase = 0.0;
        self.pitch = pitch::Pitch::default();
        self.lfo = 0.0;
        self.delay.fill(0.0);
        self.cursor = 0;
        self.low = 0.0;
        self.presence = 0.0;
        self.level = 0.0;
    }

    /// Constant analysis delay for a resynthesized voice, in mono frames.
    #[must_use]
    pub fn latency_frames(preset: &Preset, rate: f32) -> usize {
        if preset.engine == Engine::Vocal {
            0
        } else {
            spectral::Spectral::frame_size(rate)
        }
    }

    /// Apply a snapshot from a keyboard. Unchanged notes keep their phase.
    pub fn set_keys(&mut self, keys: PlayedKeys) {
        if keys == self.keys {
            return;
        }
        self.bend_ratio = (2.0 * f32::from(keys.bend.clamp(-8192, 8191))
            / (8192.0 * SEMITONES_PER_OCTAVE))
            .exp2();
        self.key_level = if keys.keyboard {
            f32::from(keys.notes.iter().map(|n| n.1).max().unwrap_or_default()) / 127.0
        } else {
            1.0
        };
        let old = self.notes;
        self.note_count = 0;
        let mut count = 0.0_f32;
        for (number, velocity) in keys.notes.into_iter().filter(|&(_, v)| v > 0) {
            let hz = self.bend_ratio
                * 440.0
                * ((f32::from(number) - 69.0) / SEMITONES_PER_OCTAVE).exp2();
            let phase = old[..]
                .iter()
                .find(|v| v.number == number)
                .map_or(0.0, |n| n.phase);
            self.notes[self.note_count] = Note {
                number,
                hz,
                phase,
                amplitude: f32::from(velocity) / 127.0,
            };
            self.note_count += 1;
            count += 1.0;
        }
        if self.note_count > 0 {
            let norm = count.sqrt();
            for note in &mut self.notes[..self.note_count] {
                note.amplitude /= norm;
            }
        }
        self.keys = keys;
    }

    fn carrier(&mut self, step: f32, reciprocal_rate: f32, waveform: Waveform) -> f32 {
        if self.keys.keyboard {
            self.notes[..self.note_count]
                .iter_mut()
                .map(|n| n.amplitude * oscillator(&mut n.phase, n.hz * reciprocal_rate, waveform))
                .sum()
        } else {
            oscillator(&mut self.phase, step, waveform)
        }
    }

    fn excitation(
        &mut self,
        preset: &Preset,
        hz: f32,
        pitch_scale: f32,
        reciprocal_rate: f32,
    ) -> (f32, f32) {
        let contour_hz = CARRIER_HZ + (hz - CARRIER_HZ) * preset.contour;
        self.vibrato_phase = (self.vibrato_phase + VOICE_VIBRATO_HZ * reciprocal_rate).fract();
        let vibrato = 1.0 + VIBRATO_SPAN * preset.vibrato * (TAU * self.vibrato_phase).sin();
        let step = contour_hz * pitch_scale * vibrato;
        let carrier = self.carrier(step, reciprocal_rate * vibrato, preset.waveform);
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        let noise =
            f32::from(u16::try_from(self.noise >> 16).expect("upper 16 bits")) / 32768.0 - 1.0;
        let secondary_step = if self.keys.keyboard && self.note_count > 0 {
            self.notes[0].hz * reciprocal_rate * vibrato
        } else {
            step
        };
        let ratio = match preset.texture {
            Texture::Double => 1.012,
            Texture::Fifth => 1.4983,
            Texture::Sub => 0.5,
            Texture::Ring => std::f32::consts::SQRT_2,
            _ => 0.0,
        };
        let excitation = match preset.texture {
            Texture::Solo => carrier,
            Texture::Breath => 0.28 * carrier + 0.72 * noise * self.key_level,
            Texture::Ring => {
                carrier
                    * (0.45
                        + 0.55
                            * oscillator(
                                &mut self.secondary_phase,
                                secondary_step * ratio,
                                Waveform::Triangle,
                            ))
            }
            _ => {
                0.67 * carrier
                    + 0.33
                        * self.key_level
                        * oscillator(
                            &mut self.secondary_phase,
                            secondary_step * ratio,
                            preset.waveform,
                        )
            }
        };
        (excitation, noise * self.key_level)
    }

    // The tap is bounded by the actual ring size before splitting into integer
    // and fractional parts. Both parts are exact within this 16K-sample buffer.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn chorus(&mut self, sample: f32, depth: f32, rate: f32) -> f32 {
        self.delay[self.cursor] = sample;
        let mut mixed = sample;
        if depth > 0.0 {
            self.lfo = (self.lfo + CHORUS_LFO_HZ / rate).fract();
            let seconds = CHORUS_SECONDS + CHORUS_SWEEP_SECONDS * depth * (TAU * self.lfo).sin();
            let delay = (seconds * rate).clamp(
                1.0,
                f32::from(u16::try_from(DELAY_CAPACITY - 2).expect("delay fits u16")),
            );
            let near = (self.cursor + DELAY_CAPACITY - delay as usize) % DELAY_CAPACITY;
            let far = (near + DELAY_CAPACITY - 1) % DELAY_CAPACITY;
            let delayed = self.delay[near] + delay.fract() * (self.delay[far] - self.delay[near]);
            mixed += depth * 0.5 * (delayed - sample);
        }
        self.cursor = (self.cursor + 1) % DELAY_CAPACITY;
        mixed
    }

    /// Process a mono block at the supplied sample rate with a validated preset.
    ///
    /// # Panics
    /// Panics if the input and output lengths differ.
    pub fn process_block(&mut self, input: &[f32], output: &mut [f32], preset: &Preset, rate: f32) {
        assert_eq!(input.len(), output.len(), "input/output length mismatch");
        let is_vocoder = preset.engine != Engine::Vocal;
        if is_vocoder {
            self.spectral.tune(preset, rate);
        }
        let reciprocal_rate = rate.recip();
        let pitch_scale =
            self.bend_ratio * (preset.pitch / SEMITONES_PER_OCTAVE).exp2() * reciprocal_rate;
        let key_ramp = smoothing(KEY_RAMP_SECONDS, rate);
        let open = !is_vocoder || !self.keys.keyboard || self.note_count > 0;
        let target = if open { 1.0 } else { 0.0 };
        let comp_attack = smoothing(COMP_ATTACK_SECONDS, rate);
        let comp_release = smoothing(COMP_RELEASE_SECONDS, rate);
        let low_coeff = -(-TAU * RUMBLE_HZ / rate).exp_m1();
        let presence_coeff = -(-TAU * PRESENCE_HZ / rate).exp_m1();
        let drive = 1.0 + MAX_DRIVE * preset.distortion;
        for (&raw, out) in input.iter().zip(output) {
            let sample = if raw.is_finite() {
                raw.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            self.low += low_coeff * (sample - self.low);
            let vocal = sample - self.low;
            self.presence += presence_coeff * (vocal - self.presence);
            let highs = vocal - self.presence;
            let (wet, aligned_dry) = if is_vocoder {
                let hz = if preset.engine == Engine::Tracked && !self.keys.keyboard {
                    self.pitch.tick(vocal, rate)
                } else {
                    CARRIER_HZ
                };
                let (excitation, noise) = self.excitation(preset, hz, pitch_scale, reciprocal_rate);
                let (wet, delayed) = self.spectral.tick(sample, excitation, noise, preset.breath);
                (
                    wet * preset.band_gain * preset.carrier_gain * self.key_level,
                    delayed,
                )
            } else {
                (vocal + (preset.formant - 1.0) * highs, sample)
            };
            let wet = if preset.compression > 0.0 {
                follow(&mut self.level, wet, comp_attack, comp_release);
                let excess = (self.level - COMP_THRESHOLD).max(0.0);
                wet * (1.0 + preset.compression * 0.45)
                    / (1.0 + COMP_SLOPE * preset.compression * excess)
            } else {
                wet
            };
            let driven = if preset.distortion > 0.0 {
                (wet * drive).tanh() / drive.sqrt()
            } else {
                wet
            };
            let effect = self.chorus(driven, preset.chorus, rate);
            let mixed = effect + preset.dry_mix * (aligned_dry - effect);
            self.gate += key_ramp * (target - self.gate);
            if self.gate < 1e-6 && !open {
                self.gate = 0.0;
            }
            let level = mixed * preset.output_gain * self.gate;
            // Soft peak limiting leaves 80% of full scale linear.

            let over = (level.abs() - KNEE).max(0.0);
            *out = if over > 0.0 && preset.dry_mix < 1.0 {
                level.signum() * (KNEE + over / (1.0 + over / (1.0 - KNEE)))
            } else {
                level.clamp(-1.0, 1.0)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Vocoder, CARRIER_HZ};
    use crate::preset::Preset;

    #[allow(clippy::cast_precision_loss)] // Test length is small, exact in f32.
    fn sine_block(length: usize, hz: f32, sample_rate: f32) -> Vec<f32> {
        (0..length)
            .map(|index| {
                let phase = std::f32::consts::TAU * hz * index as f32 / sample_rate;
                phase.sin() * 0.5
            })
            .collect()
    }

    #[test]
    fn silence_stays_quiet_with_wet_preset() {
        let mut vocoder = Vocoder::new(4);
        let input = vec![0.0; 256];
        let mut output = vec![0.0; 256];
        let preset = Preset::robot();
        vocoder.process_block(&input, &mut output, &preset, 48000.0);
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(output.iter().all(|sample| sample.abs() < 0.01));
    }

    #[test]
    fn nan_input_is_muted_not_propagated() {
        let mut vocoder = Vocoder::new(4);
        let input = vec![f32::NAN, f32::INFINITY, 0.0];
        let mut output = vec![0.0; 3];
        let preset = Preset::neutral();
        vocoder.process_block(&input, &mut output, &preset, 48000.0);
        assert!(output.iter().all(|sample| sample.is_finite()));
    }

    #[test]
    fn every_preset_processes_sine_without_panic() {
        let input = sine_block(1024, CARRIER_HZ, 48000.0);
        for preset in Preset::all() {
            let mut vocoder = Vocoder::new(preset.bands);
            let mut output = vec![0.0; input.len()];
            vocoder.process_block(&input, &mut output, &preset, 48000.0);
            assert!(output.iter().all(|sample| sample.is_finite()));
        }
    }

    #[test]
    fn ten_ms_block_stays_fast() {
        // 480 samples at 48 kHz is a 10 ms live block. The whole
        // vocoder path must stay far under the 50 ms budget.
        let input = sine_block(480, CARRIER_HZ, 48000.0);
        let mut vocoder = Vocoder::new(Preset::robot().bands);
        let mut output = vec![0.0; input.len()];
        let start = std::time::Instant::now();
        let preset = Preset::monster();
        vocoder.process_block(&input, &mut output, &preset, 48000.0);
        let elapsed = start.elapsed();
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(
            elapsed.as_millis() < 50,
            "10 ms block took {elapsed:?}, budget is 50 ms"
        );
    }

    #[test]
    #[should_panic(expected = "input/output length mismatch")]
    fn mismatched_block_lengths_panic() {
        let mut vocoder = Vocoder::new(4);
        let input = vec![0.0; 10];
        let mut output = vec![0.0; 9];
        let preset = Preset::neutral();
        vocoder.process_block(&input, &mut output, &preset, 48000.0);
    }

    #[test]
    fn low_formant_is_darker_than_high_formant() {
        let input = sine_block(16000, 1100.0, 48000.0);
        let dark = render(
            &Preset {
                formant: 0.65,
                dry_mix: 0.0,
                ..Preset::neutral()
            },
            &input,
        );
        let bright = render(
            &Preset {
                formant: 1.65,
                dry_mix: 0.0,
                ..Preset::neutral()
            },
            &input,
        );
        let tilt = |x: &[f32]| {
            energy(
                &x[4000..]
                    .windows(2)
                    .map(|s| s[0] - s[1])
                    .collect::<Vec<_>>(),
            ) / energy(&x[4000..])
        };
        assert!(
            tilt(&bright) > tilt(&dark) * 1.5,
            "formant must shift audible spectral energy"
        );
    }

    #[test]
    fn square_carrier_has_stronger_third_harmonic_than_triangle() {
        // Same neutral settings, only the waveform differs. A square
        // carrier's 3rd harmonic (330 Hz) must dominate the triangle's.
        let input = sine_block(2048, CARRIER_HZ, 48000.0);
        let goertzel = |samples: &[f32], hz: f32| {
            let omega = std::f32::consts::TAU * hz / 48000.0;
            let (mut re, mut im) = (0.0, 0.0);
            for (index, sample) in samples.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)] // Test length is small.
                let phase = omega * index as f32;
                re += sample * phase.cos();
                im += sample * phase.sin();
            }
            (re * re + im * im).sqrt()
        };
        let run = |waveform| {
            let mut vocoder = Vocoder::new(Preset::neutral().bands);
            let preset = Preset {
                waveform,
                ..Preset::neutral()
            };
            let mut output = vec![0.0; input.len()];
            vocoder.process_block(&input, &mut output, &preset, 48000.0);
            goertzel(&output[1024..], 330.0)
        };
        let square = run(crate::preset::Waveform::Square);
        let triangle = run(crate::preset::Waveform::Triangle);
        assert!(
            square > triangle,
            "square 3rd harmonic ({square}) should beat triangle ({triangle})"
        );
    }

    #[test]
    fn output_is_clamped() {
        let mut vocoder = Vocoder::new(4);
        let input = vec![1.0; 64];
        let mut output = vec![0.0; 64];
        let preset = Preset {
            output_gain: 2.0,
            ..Preset::neutral()
        };
        vocoder.process_block(&input, &mut output, &preset, 48000.0);
        assert!(output.iter().all(|sample| sample.abs() <= 1.0));
    }

    fn render(preset: &Preset, input: &[f32]) -> Vec<f32> {
        let mut voice = Vocoder::new(preset.bands);
        let mut output = vec![0.0; input.len()];
        for (dry, wet) in input.chunks(192).zip(output.chunks_mut(192)) {
            voice.process_block(dry, wet, preset, 48000.0);
        }
        output
    }

    fn energy(samples: &[f32]) -> f32 {
        samples.iter().map(|x| x * x).sum()
    }

    fn similarity(a: &[f32], b: &[f32]) -> f32 {
        let denom = (energy(a) * energy(b)).sqrt();
        a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>() / denom
    }

    #[test]
    fn factory_people_render_as_single_speakers_without_added_effects() {
        use crate::preset::{Engine, Texture, Waveform};

        // Sustained voiced input exercises vibrato, added oscillators,
        // drive and the delayed chorus tap well after the spectral warm-up.
        let input = sine_block(12_000, 183.0, 48_000.0);
        let mut count = 0;
        for voice in Preset::all().into_iter().filter(Preset::is_human_sketch) {
            let reference = Preset {
                engine: Engine::Tracked,
                waveform: Waveform::Glottal,
                texture: Texture::Solo,
                dry_mix: 0.0,
                chorus: 0.0,
                vibrato: 0.0,
                distortion: 0.0,
                ..voice.clone()
            };
            let factory = render(&voice, &input);
            let clean = render(&reference, &input);
            assert!(energy(&factory) > 1.0, "{} is silent", voice.name);
            assert!(
                factory
                    .iter()
                    .zip(clean)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{} adds processing beyond the single-speaker sketch",
                voice.name
            );
            count += 1;
        }
        assert_eq!(count, 6);
    }

    #[test]
    fn characters_are_distinct_on_the_same_spoken_phrase() {
        // Shared factory demo, a dry mono spoken phrase sampled at 24 kHz.
        let phrase: Vec<_> = include_bytes!("../../../assets/demo-24k.pcm")
            .as_chunks::<2>()
            .0
            .iter()
            .take(48000)
            .map(|&pcm| f32::from(i16::from_le_bytes(pcm)) / 32768.0)
            .collect();
        let mut rendered: Vec<(String, Box<[f32]>)> = Vec::new();
        let inverted: Vec<_> = phrase.iter().map(|x| -x).collect();
        for p in Preset::all() {
            let mut v = Vocoder::new(p.bands);
            let mut wet = vec![0.0; phrase.len()];
            v.process_block(&phrase, &mut wet, &p, 24000.0);
            assert!(
                energy(&wet) > energy(&phrase) * 0.20,
                "{} wet voice too quiet",
                p.name
            );
            assert!(
                similarity(&phrase, &wet).abs() < 0.75,
                "{} dominated by dry speech",
                p.name
            );
            let mut reverse = vec![0.0; phrase.len()];
            Vocoder::new(p.bands).process_block(&inverted, &mut reverse, &p, 24000.0);
            assert!(
                wet.iter().zip(reverse).all(|(x, y)| (x - y).abs() < 1e-5),
                "{} leaks the original mic waveform",
                p.name
            );
            for (name, other) in &rendered {
                let score = similarity(&wet, other);
                assert!(
                    score.abs() < 0.88,
                    "{} and {name} collapse to the same sound ({score})",
                    p.name
                );
            }
            rendered.push((p.name, wet.into_boxed_slice()));
        }
        assert_eq!(rendered.len(), 23);
    }

    fn tone_strength(samples: &[f32], hz: f32) -> f32 {
        let step = std::f32::consts::TAU * hz / 48000.0;
        let mut phase = 0.0_f32;
        let (mut re, mut im) = (0.0, 0.0);
        for &x in samples {
            re += x * phase.cos();
            im += x * phase.sin();
            phase = (phase + step) % std::f32::consts::TAU;
        }
        re.hypot(im)
    }

    #[test]
    fn played_chord_drives_two_notes_and_releases_to_silence() {
        use super::PlayedKeys;
        let p = Preset::robot();
        let input: Vec<_> = sine_block(16000, 223.0, 48000.0)
            .into_iter()
            .zip(sine_block(16000, 317.0, 48000.0))
            .map(|(a, b)| 0.6 * (a + b))
            .collect();
        let mut keys = PlayedKeys {
            keyboard: true,
            ..PlayedKeys::default()
        };
        keys.notes[0] = (57, 110);
        keys.notes[1] = (64, 106);
        let mut wet = vec![0.0; input.len()];
        let mut v = Vocoder::new(p.bands);
        v.set_keys(keys);
        v.process_block(&input, &mut wet, &p, 48000.0);
        for hz in [220.0, 329.63] {
            assert!(
                tone_strength(&wet[4000..], hz) > 8.0 * tone_strength(&wet[4000..], hz + 15.0),
                "played chord missing {hz} Hz"
            );
        }
        keys.bend = 8191;
        v.set_keys(keys);
        v.process_block(&input, &mut wet, &p, 48000.0);
        assert!(
            tone_strength(&wet[4000..], 246.94) > 8.0 * tone_strength(&wet[4000..], 220.0),
            "pitch wheel must bend a held note by two semitones"
        );
        v.set_keys(PlayedKeys {
            keyboard: true,
            ..PlayedKeys::default()
        });
        v.process_block(&input, &mut wet, &p, 48000.0);
        assert!(
            energy(&wet[8000..]) < 1e-8,
            "released notes must mute the entire mask"
        );
    }

    #[test]
    fn studio_vocals_keep_the_performed_note() {
        for hz in [220.0, 330.0] {
            let input = sine_block(12000, hz, 48000.0);
            for preset in [
                Preset::singing(),
                Preset::vocal_double(),
                Preset::voiceover(),
                Preset::broadcast(),
            ] {
                let wet = render(&preset, &input);
                let tail = &wet[2400..];
                let fundamental = tone_strength(tail, hz);
                for off in [hz - 10.0, hz + 10.0, hz * 0.5] {
                    assert!(
                        fundamental > 4.0 * tone_strength(tail, off),
                        "{} changed the sung note at {hz} Hz",
                        preset.name
                    );
                }
            }
        }
    }

    #[test]
    fn voiceover_levels_loud_speech_more_than_quiet_speech() {
        let soft: Vec<_> = sine_block(9600, 220.0, 48000.0)
            .into_iter()
            .map(|x| x * 0.15)
            .collect();
        let loud: Vec<_> = soft.iter().map(|x| x * 10.0).collect();
        let quiet_out = render(&Preset::voiceover(), &soft);
        let loud_out = render(&Preset::voiceover(), &loud);
        let ratio = (energy(&loud_out[4800..]) / energy(&quiet_out[4800..])).sqrt();
        assert!(
            (3.0..8.0).contains(&ratio),
            "10:1 input produced {ratio}:1 output"
        );
    }
}
