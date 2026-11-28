use std::f32::consts::TAU;

use crate::preset::Preset;

/// Carrier fundamental before pitch shift.
const CARRIER_HZ: f32 = 110.0;
/// One-pole envelope smoothing coefficient per sample.
const ENVELOPE_COEFF: f32 = 0.02;
/// Lowest analysis band cutoff.
const BASE_CUTOFF_HZ: f32 = 300.0;
/// Band spacing in octaves (half-octave).
const BAND_OCTAVE_STEP: f32 = 0.5;
/// Neutral formant cutoff before scaling.
const FORMANT_CUTOFF_HZ: f32 = 1200.0;
/// Chorus LFO rate in Hz.
const CHORUS_LFO_HZ: f32 = 0.25;
/// Base chorus delay in samples at 48 kHz.
const CHORUS_BASE_SAMPLES: usize = 441;
/// Max chorus delay deviation in samples.
const CHORUS_DEPTH_SAMPLES: f32 = 96.0;
/// Chorus buffer size; must exceed base plus depth.
const CHORUS_BUFFER_SAMPLES: usize = 1024;
/// Soft-clip drive added when distortion is 1.0.
const MAX_DRIVE: f32 = 9.0;

/// Stateful channel vocoder. One instance per audio stream.
///
/// # Panics
///
/// [`Vocoder::process_block`] panics if input and output slices differ in
/// length. [`Vocoder::new`] panics only if `bands` is zero.
#[derive(Debug)]
pub struct Vocoder {
    band_low: Vec<f32>,
    band_high: Vec<f32>,
    band_env: Vec<f32>,
    synth_low: Vec<f32>,
    synth_high: Vec<f32>,
    phase: f32,
    formant_state: f32,
    chorus_buffer: Vec<f32>,
    chorus_index: usize,
    lfo_phase: f32,
}

impl Vocoder {
    /// Create a vocoder with `bands` analysis bands.
    ///
    /// # Panics
    ///
    /// Panics if `bands` is zero.
    #[must_use]
    pub fn new(bands: usize) -> Self {
        assert_ne!(bands, 0, "bands must be at least 1");
        Self {
            band_low: vec![0.0; bands],
            band_high: vec![0.0; bands],
            band_env: vec![0.0; bands],
            synth_low: vec![0.0; bands],
            synth_high: vec![0.0; bands],
            phase: 0.0,
            formant_state: 0.0,
            chorus_buffer: vec![0.0; CHORUS_BUFFER_SAMPLES],
            chorus_index: 0,
            lfo_phase: 0.0,
        }
    }

    /// Zero all internal state (use when switching presets).
    pub fn reset(&mut self) {
        self.band_low.fill(0.0);
        self.band_high.fill(0.0);
        self.band_env.fill(0.0);
        self.synth_low.fill(0.0);
        self.synth_high.fill(0.0);
        self.chorus_buffer.fill(0.0);
        self.phase = 0.0;
        self.formant_state = 0.0;
        self.chorus_index = 0;
        self.lfo_phase = 0.0;
    }

    /// Process one mono block from `input` into `output`.
    ///
    /// Non-finite input samples are treated as silence so a single bad
    /// sample cannot screech through the chain. Output is clamped to
    /// full scale.
    ///
    /// # Panics
    ///
    /// Panics if `input` and `output` differ in length.
    pub fn process_block(
        &mut self,
        input: &[f32],
        output: &mut [f32],
        preset: &Preset,
        sample_rate: f32,
    ) {
        assert_eq!(input.len(), output.len(), "input/output length mismatch");
        if self.band_low.len() != preset.bands {
            self.band_low = vec![0.0; preset.bands];
            self.band_high = vec![0.0; preset.bands];
            self.band_env = vec![0.0; preset.bands];
            self.synth_low = vec![0.0; preset.bands];
            self.synth_high = vec![0.0; preset.bands];
        }
        for (input_sample, output_sample) in input.iter().zip(output.iter_mut()) {
            let clean = if input_sample.is_finite() {
                input_sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            *output_sample = self.process_sample(clean, preset, sample_rate);
        }
    }

    fn process_sample(&mut self, sample: f32, preset: &Preset, sample_rate: f32) -> f32 {
        self.update_bands(sample, sample_rate);
        let carrier = self.next_carrier(preset, sample_rate);
        let vocoded = self.synthesize(carrier, preset, sample_rate);
        let shaped = self.apply_formant(vocoded, preset, sample_rate);
        let driven = Self::apply_distortion(shaped, preset.distortion);
        let chorused = self.apply_chorus(driven, preset.chorus, sample_rate);
        let mixed = chorused * (1.0 - preset.dry_mix) + sample * preset.dry_mix;
        (mixed * preset.output_gain).clamp(-1.0, 1.0)
    }

    #[allow(clippy::cast_precision_loss)] // Band index is under 25, exact in f32.
    fn update_bands(&mut self, sample: f32, sample_rate: f32) {
        for (index, (low, (high, envelope))) in self
            .band_low
            .iter_mut()
            .zip(self.band_high.iter_mut().zip(self.band_env.iter_mut()))
            .enumerate()
        {
            let low_cutoff =
                BASE_CUTOFF_HZ * 2.0f32.powf(index as f32 * BAND_OCTAVE_STEP - BAND_OCTAVE_STEP);
            let high_cutoff =
                BASE_CUTOFF_HZ * 2.0f32.powf(index as f32 * BAND_OCTAVE_STEP + BAND_OCTAVE_STEP);
            *low += Self::alpha(low_cutoff, sample_rate) * (sample - *low);
            *high += Self::alpha(high_cutoff, sample_rate) * (sample - *high);
            let band = (*high - *low).abs();
            *envelope += ENVELOPE_COEFF * (band - *envelope);
        }
    }

    fn alpha(cutoff: f32, sample_rate: f32) -> f32 {
        let step = TAU * cutoff / sample_rate;
        (1.0 - (-step).exp()).clamp(0.0, 1.0)
    }

    #[allow(clippy::cast_precision_loss)] // Band index is under 25, exact in f32.
    fn synthesize(&mut self, carrier: f32, preset: &Preset, sample_rate: f32) -> f32 {
        let bands = self.band_env.len();
        if bands == 0 {
            return 0.0;
        }
        let mut sum = 0.0;
        for (index, (low, (high, envelope))) in self
            .synth_low
            .iter_mut()
            .zip(self.synth_high.iter_mut().zip(self.band_env.iter()))
            .enumerate()
        {
            let low_cutoff =
                BASE_CUTOFF_HZ * 2.0f32.powf(index as f32 * BAND_OCTAVE_STEP - BAND_OCTAVE_STEP);
            let high_cutoff =
                BASE_CUTOFF_HZ * 2.0f32.powf(index as f32 * BAND_OCTAVE_STEP + BAND_OCTAVE_STEP);
            *low += Self::alpha(low_cutoff, sample_rate) * (carrier - *low);
            *high += Self::alpha(high_cutoff, sample_rate) * (carrier - *high);
            let denom = (bands - 1).max(1) as f32;
            let weight = 2.0f32.powf(preset.band_bias * (index as f32 / denom - 0.5));
            sum += (*high - *low) * envelope * weight;
        }
        sum * preset.band_gain * preset.carrier_gain
    }

    fn next_carrier(&mut self, preset: &Preset, sample_rate: f32) -> f32 {
        let freq = CARRIER_HZ * 2.0f32.powf(preset.pitch / 12.0);
        self.phase += TAU * freq / sample_rate;
        if self.phase >= TAU {
            self.phase -= TAU;
        }
        let phase = self.phase / TAU;
        let saw = phase * 2.0 - 1.0;
        match preset.waveform {
            crate::preset::Waveform::Square => saw.signum(),
            crate::preset::Waveform::Triangle => saw.abs() * 2.0 - 1.0,
            crate::preset::Waveform::Saw => saw.clamp(-1.0, 1.0),
        }
    }

    fn apply_formant(&mut self, sample: f32, preset: &Preset, sample_rate: f32) -> f32 {
        // One-pole lowpass: low formant darkens, high formant brightens.
        let cutoff = FORMANT_CUTOFF_HZ * preset.formant;
        let step = TAU * cutoff / sample_rate;
        let alpha = (1.0 - (-step).exp()).clamp(0.0, 1.0);
        self.formant_state += alpha * (sample - self.formant_state);
        self.formant_state
    }

    fn apply_distortion(sample: f32, drive: f32) -> f32 {
        if drive <= 0.0 {
            sample
        } else {
            let total = 1.0 + drive * MAX_DRIVE;
            (sample * total).tanh()
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )] // Delay clamped to 1..=1023 before cast.
    fn apply_chorus(&mut self, sample: f32, depth: f32, sample_rate: f32) -> f32 {
        if depth <= 0.0 {
            return sample;
        }
        self.lfo_phase += TAU * CHORUS_LFO_HZ / sample_rate;
        if self.lfo_phase >= TAU {
            self.lfo_phase -= TAU;
        }
        let delay_offset = self.lfo_phase.sin() * CHORUS_DEPTH_SAMPLES * depth;
        let delay = (CHORUS_BASE_SAMPLES as f32 + delay_offset).clamp(1.0, 1023.0) as usize;
        let buffer_len = CHORUS_BUFFER_SAMPLES;
        let read_index = (self.chorus_index + buffer_len - delay) % buffer_len;
        let delayed = self.chorus_buffer[read_index];
        self.chorus_buffer[self.chorus_index] = sample;
        self.chorus_index = (self.chorus_index + 1) % buffer_len;
        sample * (1.0 - depth * 0.5) + delayed * depth * 0.5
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
    #[allow(clippy::cast_precision_loss)] // Test length is small, exact in f32.
    fn low_formant_is_darker_than_high_formant() {
        let input = sine_block(1024, CARRIER_HZ, 48000.0);
        let mut dark = Vocoder::new(Preset::neutral().bands);
        let mut bright = Vocoder::new(Preset::neutral().bands);
        let mut dark_out = vec![0.0; input.len()];
        let mut bright_out = vec![0.0; input.len()];
        let dark_preset = Preset {
            formant: 0.5,
            ..Preset::neutral()
        };
        let bright_preset = Preset {
            formant: 2.0,
            ..Preset::neutral()
        };
        dark.process_block(&input, &mut dark_out, &dark_preset, 48000.0);
        bright.process_block(&input, &mut bright_out, &bright_preset, 48000.0);
        let rms = |samples: &[f32]| {
            (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32)
                .sqrt()
        };
        assert!(rms(&dark_out) < rms(&bright_out));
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
}
