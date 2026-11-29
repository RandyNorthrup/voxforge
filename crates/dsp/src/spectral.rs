use crate::preset::Preset;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::{fmt, sync::Arc};

const OVERLAP: usize = 4;
const NORMAL_WINDOW_SUM: f32 = 1.5; // Four periodic Hann windows squared.
const AIR_HZ: f32 = 5000.0;
const MIN_CARRIER_POWER: f32 = 1e-8;
const MAX_RADIUS: usize = 28;
const DEFAULT_SMOOTH_HZ: f32 = 115.0;

/// Causal overlap-add synthesizer. Only the modulator magnitude envelope
/// transfers to the output. Phase and excitation always come from the carrier.
pub(crate) struct Spectral {
    size: usize,
    cursor: usize,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex32>,
    voice: Vec<f32>,
    carrier: Vec<f32>,
    noise: Vec<f32>,
    overlap: Vec<f32>,
    window: Vec<f32>,
    voice_fft: Vec<Complex32>,
    carrier_fft: Vec<Complex32>,
    noise_fft: Vec<Complex32>,
    power: Vec<f32>,
    envelope: Vec<f32>,
    kernel: Vec<f32>,
    bins: Vec<Bin>,
    tuning: Option<(usize, f32, f32, f32, f32)>,
}

#[derive(Clone, Copy, Default)]
struct Bin {
    lower: usize,
    fraction: f32,
    gain: f32,
    air: f32,
}

impl fmt::Debug for Spectral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Spectral")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl Spectral {
    pub(crate) fn frame_size(rate: f32) -> usize {
        match rate {
            r if r <= 15_000.0 => 256,
            r if r <= 30_000.0 => 512,
            r if r <= 60_000.0 => 1024,
            r if r <= 120_000.0 => 2048,
            _ => 4096,
        }
    }

    pub(crate) fn new(rate: f32) -> Self {
        let size = Self::frame_size(rate);
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(size);
        let inverse = planner.plan_fft_inverse(size);
        let scratch = vec![
            Complex32::default();
            forward
                .get_inplace_scratch_len()
                .max(inverse.get_inplace_scratch_len())
        ];
        let n = f32::from(u16::try_from(size).expect("FFT size fits u16"));
        let window = (0..u16::try_from(size).expect("FFT size fits u16"))
            .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * f32::from(i) / n).cos())
            .collect();
        let bins = size / 2 + 1;
        Self {
            size,
            cursor: 0,
            forward,
            inverse,
            scratch,
            voice: vec![0.0; size],
            carrier: vec![0.0; size],
            noise: vec![0.0; size],
            overlap: vec![0.0; size],
            window,
            voice_fft: vec![Complex32::default(); size],
            carrier_fft: vec![Complex32::default(); size],
            noise_fft: vec![Complex32::default(); size],
            power: vec![0.0; bins],
            envelope: vec![0.0; bins],
            kernel: Vec::with_capacity(2 * MAX_RADIUS + 1),
            bins: vec![Bin::default(); bins],
            tuning: None,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.cursor = 0;
        self.voice.fill(0.0);
        self.carrier.fill(0.0);
        self.noise.fill(0.0);
        self.overlap.fill(0.0);
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Warped index and kernel radius are bounded by the allocated FFT.
    pub(crate) fn tune(&mut self, p: &Preset, rate: f32) {
        let key = (p.bands, p.formant, p.band_bias, p.breath, rate);
        if self.tuning == Some(key) {
            return;
        }
        if self.size != Self::frame_size(rate) {
            *self = Self::new(rate);
        }
        self.tuning = Some(key);
        let half = u16::try_from(self.size / 2).expect("FFT fits u16");
        let resolution = rate / (2.0 * f32::from(half));
        let sigma = (DEFAULT_SMOOTH_HZ * 18.0
            / f32::from(u16::try_from(p.bands).expect("validated bands"))
            / resolution)
            .clamp(1.0, 9.0);
        let radius = (3.0 * sigma).ceil() as i16;
        self.kernel.clear();
        self.kernel
            .extend((-radius..=radius).map(|i| (-0.5 * (f32::from(i) / sigma).powi(2)).exp()));
        let norm: f32 = self.kernel.iter().sum();
        for tap in &mut self.kernel {
            *tap /= norm;
        }
        for (i, bin) in (0..=half).zip(&mut self.bins) {
            let hz = f32::from(i) * resolution;
            // Keep the highest fricative bands in place as voiced resonances move.
            let warp = 1.0 + (p.formant - 1.0) / (1.0 + (hz / AIR_HZ).powi(4));
            let source = (f32::from(i) / warp).clamp(0.0, f32::from(half));
            let octave = (hz.max(100.0) / 1000.0).log2().clamp(-3.0, 3.0);
            *bin = Bin {
                lower: source as usize,
                fraction: source.fract(),
                gain: (p.band_bias * octave * 0.20).exp2(),
                air: (hz / AIR_HZ).clamp(0.0, 1.0).powf(1.6),
            };
        }
    }

    fn smooth(power: &[f32], i: usize, kernel: &[f32]) -> f32 {
        let radius = kernel.len() / 2;
        let last = power.len() - 1;
        if i >= radius && i + radius <= last {
            power[i - radius..=i + radius]
                .iter()
                .zip(kernel)
                .map(|(v, w)| v * w)
                .sum()
        } else {
            kernel
                .iter()
                .enumerate()
                .map(|(k, w)| power[(i + k).saturating_sub(radius).min(last)] * w)
                .sum()
        }
    }

    fn frame(&mut self, breath: f32) {
        let mask = self.size - 1;
        for i in 0..self.size {
            let j = (self.cursor + i) & mask;
            let win = self.window[i];
            self.voice_fft[i] = Complex32::new(self.voice[j] * win, 0.0);
            self.carrier_fft[i] = Complex32::new(self.carrier[j] * win, 0.0);
            self.noise_fft[i] = Complex32::new(self.noise[j] * win, 0.0);
        }
        self.forward
            .process_with_scratch(&mut self.voice_fft, &mut self.scratch);
        self.forward
            .process_with_scratch(&mut self.carrier_fft, &mut self.scratch);
        self.forward
            .process_with_scratch(&mut self.noise_fft, &mut self.scratch);
        for (p, x) in self.power.iter_mut().zip(&self.voice_fft) {
            *p = x.norm_sqr();
        }
        for (i, value) in self.envelope.iter_mut().enumerate() {
            *value = Self::smooth(&self.power, i, &self.kernel);
        }
        for (i, b) in self.bins.iter().enumerate() {
            let tone = self.carrier_fft[i] * (1.0 - b.air);
            let air = self.noise_fft[i] * b.air.max(breath.max(0.035));
            self.carrier_fft[i] = tone + air;
            self.power[i] = self.carrier_fft[i].norm_sqr();
        }
        let last = self.bins.len() - 1;
        for (i, b) in self.bins.iter().enumerate() {
            let left = self.envelope[b.lower];
            let right = self.envelope[(b.lower + 1).min(last)];
            let target = left + b.fraction * (right - left);
            let current = Self::smooth(&self.power, i, &self.kernel).max(MIN_CARRIER_POWER);
            self.carrier_fft[i] *= (target.max(0.0) / current).sqrt() * b.gain;
            if i > 0 && i < last {
                self.carrier_fft[self.size - i] = self.carrier_fft[i].conj();
            }
        }
        self.inverse
            .process_with_scratch(&mut self.carrier_fft, &mut self.scratch);
        let norm =
            1.0 / (f32::from(u16::try_from(self.size).expect("FFT fits u16")) * NORMAL_WINDOW_SUM);
        for i in 0..self.size {
            self.overlap[(self.cursor + i) & mask] +=
                self.carrier_fft[i].re * self.window[i] * norm;
        }
    }

    pub(crate) fn tick(&mut self, mic: f32, carrier: f32, noise: f32, breath: f32) -> (f32, f32) {
        let i = self.cursor;
        let wet = self.overlap[i];
        let dry = self.voice[i];
        self.overlap[i] = 0.0;
        self.voice[i] = mic;
        self.carrier[i] = carrier;
        self.noise[i] = noise;
        self.cursor = (i + 1) & (self.size - 1);
        if self.cursor.is_multiple_of(self.size / OVERLAP) {
            self.frame(breath);
        }
        (wet, dry)
    }
}
