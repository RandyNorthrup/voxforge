//! The shared streaming voice processor used by live audio and file renders.
use std::f32::consts::TAU;

use crate::fx::{smoothing, Crusher, Echo, Gate, Reverb, Tone};
use crate::num::{index, real};
use crate::pitch::Pitch;
use crate::preset::{Engine, Preset, Texture, Waveform};
use crate::psola::{Morph, Voicing};
use crate::spectral::Spectral;

const CARRIER_HZ: f32 = 110.0;
const SEMITONES_PER_OCTAVE: f32 = 12.0;
const CONCERT_A_HZ: f32 = 440.0;
const CONCERT_A_NOTE: f32 = 69.0;
const MAX_VELOCITY: f32 = 127.0;
const BEND_SEMITONES: f32 = 2.0;
const BEND_RANGE: f32 = 8192.0;
const COMP_ATTACK_SECONDS: f32 = 0.006;
const COMP_RELEASE_SECONDS: f32 = 0.110;
const COMP_THRESHOLD: f32 = 0.16;
const COMP_SLOPE: f32 = 4.0;
const COMP_MAKEUP: f32 = 0.45;
/// Removes DC and subsonic rumble without thinning low voices.
const RUMBLE_HZ: f32 = 30.0;
const VOICE_VIBRATO_HZ: f32 = 5.2;
const VIBRATO_SPAN: f32 = 0.075;
const NOISE_SEED: u32 = 0x4315_7A31;
const CHORUS_LFO_HZ: f32 = 0.72;
const CHORUS_SECONDS: f32 = 0.017;
const CHORUS_SWEEP_SECONDS: f32 = 0.0036;
const CHORUS_HEADROOM_SECONDS: f32 = 0.03;
const KNEE: f32 = 0.8;
const MAX_DRIVE: f32 = 3.0;
const KEY_RAMP_SECONDS: f32 = 0.004;
const SILENT: f32 = 1e-6;
/// Share of breath noise in the `breath` texture.
const BREATH_TEXTURE: f32 = 0.72;
/// Whisper level that matches the loudness of the voiced sound it replaces.
const WHISPER_GAIN: f32 = 1.4;
/// Detuned and harmony carrier layers of the synthetic engines.
const DOUBLE_RATIO: f32 = 1.012;
const FIFTH_RATIO: f32 = 1.4983;
const SUB_RATIO: f32 = 0.5;
const LAYER_LEAD: f32 = 0.67;
const LAYER_SECOND: f32 = 0.33;

fn follow(level: &mut f32, input: f32, attack: f32, release: f32) {
    let difference = input.abs() - *level;
    *level += difference * if difference > 0.0 { attack } else { release };
}

/// Up to eight simultaneous notes, ordered by MIDI number.
pub const POLYPHONY: usize = 8;

/// Sample rates the processor accepts, in Hz.
pub const RATES: std::ops::RangeInclusive<u32> = 8_000..=768_000;

/// Notes held on a keyboard. Held notes set the pitch of the voice. With no
/// notes held the voice follows the performer, unless `gate` is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayedKeys {
    /// When true, the voice is silent until a note is held.
    pub gate: bool,
    /// Centered 14-bit MIDI pitch wheel, spanning two semitones either way.
    pub bend: i16,
    /// MIDI note and velocity. Zero velocity marks an unused slot.
    pub notes: [(u8, u8); POLYPHONY],
}

/// Microphone conditioning applied ahead of every voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    /// Linear gain applied to the microphone.
    pub gain: f32,
    /// Linear level below which the microphone is muted. Zero disables the gate.
    pub gate: f32,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            gain: 1.0,
            gate: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Note {
    number: u8,
    phase: f32,
    hz: f32,
    amplitude: f32,
}

fn oscillator(phase: &mut f32, step: f32, waveform: Waveform) -> f32 {
    const PULSE_WIDTH: f32 = 0.24;
    const GLOTTAL_OPEN: f32 = 0.4;
    const GLOTTAL_RETURN: f32 = 0.16;
    const GLOTTAL_CLOSURE: f32 = -2.5;
    *phase = (*phase + step).fract();
    let saw = 2.0 * *phase - 1.0;
    match waveform {
        Waveform::Saw => saw,
        Waveform::Square => saw.signum(),
        Waveform::Triangle => 2.0 * saw.abs() - 1.0,
        Waveform::Pulse => {
            if *phase < PULSE_WIDTH {
                1.0 - PULSE_WIDTH
            } else {
                -PULSE_WIDTH
            }
        }
        Waveform::Glottal => {
            if *phase < GLOTTAL_OPEN {
                (std::f32::consts::PI * *phase / GLOTTAL_OPEN).sin()
            } else if *phase < GLOTTAL_OPEN + GLOTTAL_RETURN {
                GLOTTAL_CLOSURE
                    * (std::f32::consts::PI * (*phase - GLOTTAL_OPEN) / GLOTTAL_RETURN).sin()
            } else {
                0.0
            }
        }
    }
}

/// Shared streaming processor. Filter, envelope and delay state persist across blocks.
#[derive(Debug)]
pub struct Vocoder {
    rate: f32,
    input: Input,
    mic_gate: Gate,
    spectral: Spectral,
    morph: Morph,
    pitch: Pitch,
    tracked_hz: f32,
    phase: f32,
    noise: u32,
    vibrato_phase: f32,
    secondary_phase: f32,
    ring_phase: f32,
    bend_ratio: f32,
    key_level: f32,
    keys: PlayedKeys,
    notes: [Note; POLYPHONY],
    targets: [(f32, f32); POLYPHONY],
    note_count: usize,
    key_gate: f32,
    lfo: f32,
    chorus_line: Vec<f32>,
    cursor: usize,
    low: f32,
    level: f32,
    tone: Tone,
    crusher: Crusher,
    echo: Echo,
    reverb: Reverb,
}

impl Vocoder {
    /// Allocate every buffer for a sample rate before audio starts.
    ///
    /// # Panics
    /// Panics for a sample rate outside [`RATES`]. Callers that take a rate
    /// from a device or a file check it first.
    #[must_use]
    pub fn new(rate: f32) -> Self {
        assert!(
            Self::supports(rate),
            "sample rate {rate} is outside 8 kHz to 768 kHz"
        );
        let chorus_frames =
            index(rate * (CHORUS_SECONDS + CHORUS_SWEEP_SECONDS + CHORUS_HEADROOM_SECONDS));
        Self {
            rate,
            input: Input::default(),
            mic_gate: Gate::new(),
            spectral: Spectral::new(rate),
            morph: Morph::new(rate),
            pitch: Pitch::new(rate),
            tracked_hz: CARRIER_HZ,
            phase: 0.0,
            noise: NOISE_SEED,
            vibrato_phase: 0.0,
            secondary_phase: 0.0,
            ring_phase: 0.0,
            bend_ratio: 1.0,
            key_level: 1.0,
            keys: PlayedKeys::default(),
            notes: [Note::default(); POLYPHONY],
            targets: [(0.0, 0.0); POLYPHONY],
            note_count: 0,
            key_gate: 1.0,
            lfo: 0.0,
            chorus_line: vec![0.0; chorus_frames.max(4)],
            cursor: 0,
            low: 0.0,
            level: 0.0,
            tone: Tone::new(),
            crusher: Crusher::default(),
            echo: Echo::new(rate),
            reverb: Reverb::new(rate),
        }
    }

    /// Whether a sample rate is inside [`RATES`].
    #[must_use]
    pub fn supports(rate: f32) -> bool {
        #[allow(clippy::cast_precision_loss)] // The bounds are exact in f32.
        let range = *RATES.start() as f32..=*RATES.end() as f32;
        range.contains(&rate)
    }

    /// Clear the preceding voice without reallocating the audio buffers.
    /// Held keys and microphone settings stay in place.
    pub fn reset(&mut self) {
        // Settle the key gate where the held keys put it.
        self.key_gate = if self.keys.gate && self.note_count == 0 {
            0.0
        } else {
            1.0
        };
        self.mic_gate.reset();
        self.spectral.reset();
        self.morph.reset();
        self.pitch.reset();
        self.tracked_hz = CARRIER_HZ;
        self.phase = 0.0;
        self.noise = NOISE_SEED;
        self.vibrato_phase = 0.0;
        self.secondary_phase = 0.0;
        self.ring_phase = 0.0;
        self.lfo = 0.0;
        self.chorus_line.fill(0.0);
        self.cursor = 0;
        self.low = 0.0;
        self.level = 0.0;
        self.tone.reset();
        self.crusher.reset();
        self.echo.reset();
        self.reverb.reset();
    }

    /// Constant delay between input and output for a voice, in mono frames.
    #[must_use]
    pub fn latency_frames(preset: &Preset, rate: f32) -> usize {
        match preset.engine {
            Engine::Vocal => 0,
            Engine::Vocoder | Engine::Tracked => Spectral::frame_size(rate),
            Engine::Morph => Morph::latency(rate, preset.formant),
        }
    }

    /// Set the microphone gain and noise gate.
    pub fn set_input(&mut self, input: Input) {
        self.input = input;
    }

    /// Apply a snapshot from a keyboard. Unchanged notes keep their phase.
    pub fn set_keys(&mut self, keys: PlayedKeys) {
        if keys == self.keys {
            return;
        }
        self.bend_ratio = (BEND_SEMITONES * f32::from(keys.bend.clamp(-8192, 8191))
            / (BEND_RANGE * SEMITONES_PER_OCTAVE))
            .exp2();
        let old = self.notes;
        self.note_count = 0;
        let mut loudest = 0.0_f32;
        for (number, velocity) in keys.notes.into_iter().filter(|&(_, v)| v > 0) {
            let hz = self.bend_ratio
                * CONCERT_A_HZ
                * ((f32::from(number) - CONCERT_A_NOTE) / SEMITONES_PER_OCTAVE).exp2();
            let phase = old
                .iter()
                .find(|v| v.number == number)
                .map_or(0.0, |n| n.phase);
            let amplitude = f32::from(velocity.min(127)) / MAX_VELOCITY;
            self.notes[self.note_count] = Note {
                number,
                phase,
                hz,
                amplitude,
            };
            self.targets[self.note_count] = (hz, amplitude);
            loudest = loudest.max(amplitude);
            self.note_count += 1;
        }
        if self.note_count > 0 {
            let norm = real(self.note_count).sqrt();
            for note in &mut self.notes[..self.note_count] {
                note.amplitude /= norm;
            }
        }
        self.key_level = if self.note_count > 0 { loudest } else { 1.0 };
        self.keys = keys;
    }

    fn carrier(&mut self, step: f32, reciprocal_rate: f32, waveform: Waveform) -> f32 {
        if self.note_count > 0 {
            self.notes[..self.note_count]
                .iter_mut()
                .map(|n| n.amplitude * oscillator(&mut n.phase, n.hz * reciprocal_rate, waveform))
                .sum()
        } else {
            oscillator(&mut self.phase, step, waveform)
        }
    }

    fn white(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f32::from(u16::try_from(self.noise >> 16).expect("upper 16 bits")) / 32_768.0 - 1.0
    }

    /// Synthetic carrier and breath noise for the vocoder engines.
    fn excitation(
        &mut self,
        preset: &Preset,
        hz: f32,
        wobble: f32,
        pitch_scale: f32,
    ) -> (f32, f32) {
        let reciprocal_rate = self.rate.recip();
        let contour_hz = CARRIER_HZ + (hz - CARRIER_HZ) * preset.contour.min(1.0);
        let step = contour_hz * pitch_scale * wobble;
        let carrier = self.carrier(step, reciprocal_rate * wobble, preset.waveform);
        let noise = self.white();
        let secondary_step = if self.note_count > 0 {
            self.notes[0].hz * reciprocal_rate * wobble
        } else {
            step
        };
        let ratio = match preset.texture {
            Texture::Double => DOUBLE_RATIO,
            Texture::Fifth => FIFTH_RATIO,
            Texture::Sub => SUB_RATIO,
            Texture::Ring => std::f32::consts::SQRT_2,
            Texture::Solo | Texture::Breath => 0.0,
        };
        let excitation = match preset.texture {
            Texture::Solo => carrier,
            Texture::Breath => {
                (1.0 - BREATH_TEXTURE) * carrier + BREATH_TEXTURE * noise * self.key_level
            }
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
            Texture::Double | Texture::Fifth | Texture::Sub => {
                LAYER_LEAD * carrier
                    + LAYER_SECOND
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

    fn chorus(&mut self, sample: f32, depth: f32) -> f32 {
        let size = self.chorus_line.len();
        self.chorus_line[self.cursor] = sample;
        let mut mixed = sample;
        if depth > 0.0 {
            self.lfo = (self.lfo + CHORUS_LFO_HZ / self.rate).fract();
            let seconds = CHORUS_SECONDS + CHORUS_SWEEP_SECONDS * depth * (TAU * self.lfo).sin();
            let delay = (seconds * self.rate).clamp(1.0, real(size - 2));
            let near = (self.cursor + size - index(delay)) % size;
            let far = (near + size - 1) % size;
            let delayed = self.chorus_line[near]
                + delay.fract() * (self.chorus_line[far] - self.chorus_line[near]);
            mixed += depth * 0.5 * (delayed - sample);
        }
        self.cursor = (self.cursor + 1) % size;
        mixed
    }

    /// One sample through the selected engine. Returns the transformed
    /// voice and the input delayed to line up with it.
    fn engine(&mut self, preset: &Preset, sample: f32, vocal: f32, block: &Block) -> (f32, f32) {
        self.vibrato_phase = (self.vibrato_phase + VOICE_VIBRATO_HZ / self.rate).fract();
        let wobble = 1.0 + VIBRATO_SPAN * preset.vibrato * (TAU * self.vibrato_phase).sin();
        match preset.engine {
            Engine::Vocal => (vocal, sample),
            Engine::Vocoder | Engine::Tracked => {
                let estimate = self.pitch.tick(vocal);
                if estimate.voiced {
                    self.tracked_hz = self.rate / estimate.period;
                }
                let hz = if preset.engine == Engine::Tracked {
                    self.tracked_hz
                } else {
                    CARRIER_HZ
                };
                let (excitation, noise) =
                    self.excitation(preset, hz, wobble, block.pitch_ratio / self.rate);
                let (wet, delayed) = self.spectral.tick(sample, excitation, noise, preset.breath);
                (
                    wet * preset.band_gain * preset.carrier_gain * self.key_level,
                    delayed,
                )
            }
            Engine::Morph => {
                let estimate = self.pitch.tick(vocal);
                let voicing = Voicing {
                    ratio: block.pitch_ratio,
                    formant: preset.formant,
                    contour: preset.contour,
                    wobble,
                    growl: preset.growl,
                    tune: preset.tune,
                    key: preset.tune_key,
                    scale: preset.tune_scale,
                    texture: preset.texture,
                    notes: &self.targets[..self.note_count],
                };
                let (mut wet, delayed) = self.morph.tick(vocal, estimate, &voicing);
                if block.whisper > 0.0 {
                    let noise = self.white() * self.key_level;
                    let source = self.morph.tap(block.whisper_lag);
                    let (hiss, _) = self.spectral.tick(source, 0.0, noise, 1.0);
                    wet = wet * (1.0 - block.whisper) + hiss * block.whisper * WHISPER_GAIN;
                }
                (wet, delayed)
            }
        }
    }

    /// Grit, tone, dynamics and space applied after the engine.
    fn effects(&mut self, preset: &Preset, wet: f32, dry: f32, block: &Block) -> f32 {
        let rate = self.rate;
        let wet = if preset.ring > 0.0 {
            self.ring_phase = (self.ring_phase + preset.ring_hz / rate).fract();
            wet * (1.0 - preset.ring + preset.ring * (TAU * self.ring_phase).sin())
        } else {
            wet
        };
        let wet = if preset.distortion > 0.0 {
            (wet * block.drive).tanh() / block.drive.sqrt()
        } else {
            wet
        };
        let wet = self.crusher.tick(wet, preset.crush, rate);
        let wet = self.tone.tick(wet);
        let wet = if preset.compression > 0.0 {
            follow(&mut self.level, wet, block.comp_attack, block.comp_release);
            let excess = (self.level - COMP_THRESHOLD).max(0.0);
            wet * (1.0 + preset.compression * COMP_MAKEUP)
                / (1.0 + COMP_SLOPE * preset.compression * excess)
        } else {
            wet
        };
        let effect = self.chorus(wet, preset.chorus);
        let mixed = effect + preset.dry_mix * (dry - effect);
        let mixed = self.echo.tick(mixed, preset, rate);
        self.reverb.tick(mixed, preset.reverb, preset.room)
    }

    /// Process a mono block with a validated preset.
    ///
    /// The rate normally matches the one given to [`Vocoder::new`]. A different
    /// supported rate rebuilds the processor, which allocates and clears its
    /// state, so live callers keep one rate per processor. A rate outside
    /// [`RATES`] produces silence.
    ///
    /// # Panics
    /// Panics if the input and output lengths differ.
    pub fn process_block(&mut self, input: &[f32], output: &mut [f32], preset: &Preset, rate: f32) {
        assert_eq!(input.len(), output.len(), "input/output length mismatch");
        if !Self::supports(rate) {
            output.fill(0.0);
            return;
        }
        if rate.to_bits() != self.rate.to_bits() {
            let (keys, settings) = (self.keys, self.input);
            *self = Self::new(rate);
            self.input = settings;
            self.set_keys(keys);
        }
        let whisper = match (preset.engine, preset.texture) {
            (Engine::Morph, Texture::Breath) => preset.breath.max(BREATH_TEXTURE),
            (Engine::Morph, _) => preset.breath,
            _ => 0.0,
        };
        if matches!(preset.engine, Engine::Vocoder | Engine::Tracked) || whisper > 0.0 {
            self.spectral.tune(preset, rate);
        }
        self.tone.tune(preset, rate);
        let block = Block {
            pitch_ratio: self.bend_ratio * (preset.pitch / SEMITONES_PER_OCTAVE).exp2(),
            whisper,
            whisper_lag: Self::latency_frames(preset, rate)
                .saturating_sub(Spectral::frame_size(rate)),
            drive: 1.0 + MAX_DRIVE * preset.distortion,
            comp_attack: smoothing(COMP_ATTACK_SECONDS, rate),
            comp_release: smoothing(COMP_RELEASE_SECONDS, rate),
        };
        let key_ramp = smoothing(KEY_RAMP_SECONDS, rate);
        let open = !self.keys.gate || self.note_count > 0;
        let target = if open { 1.0 } else { 0.0 };
        let low_coeff = -(-TAU * RUMBLE_HZ / rate).exp_m1();
        for (&raw, out) in input.iter().zip(output) {
            let sample = if raw.is_finite() {
                (raw * self.input.gain).clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let sample = sample * self.mic_gate.tick(sample, self.input.gate, rate);
            self.low += low_coeff * (sample - self.low);
            let vocal = sample - self.low;
            let (wet, aligned_dry) = self.engine(preset, sample, vocal, &block);
            let mixed = self.effects(preset, wet, aligned_dry, &block);
            self.key_gate += key_ramp * (target - self.key_gate);
            if self.key_gate < SILENT && !open {
                self.key_gate = 0.0;
            }
            let level = mixed * preset.output_gain * self.key_gate;
            // Soft peak limiting leaves 80% of full scale linear.
            let over = (level.abs() - KNEE).max(0.0);
            *out = if over > 0.0 {
                level.signum() * (KNEE + over / (1.0 + over / (1.0 - KNEE)))
            } else {
                level
            };
        }
    }
}

/// Values that stay fixed for one processed block.
struct Block {
    pitch_ratio: f32,
    whisper: f32,
    whisper_lag: usize,
    drive: f32,
    comp_attack: f32,
    comp_release: f32,
}

#[cfg(test)]
mod tests;
