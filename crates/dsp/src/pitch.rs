//! Fundamental period and voicing from a YIN analysis of a band-limited,
//! decimated copy of the voice.
use crate::fx::{Biquad, BUTTERWORTH_Q};
use crate::num::{index, real};

const ANALYSIS_HZ: f32 = 8000.0;
/// Keeps every fundamental in range and removes consonant noise.
const LOWPASS_HZ: f32 = 1100.0;
/// Lower voices are handled as unpitched creak.
pub(crate) const MIN_HZ: f32 = 75.0;
const MAX_HZ: f32 = 1000.0;
const WINDOW_SECONDS: f32 = 0.020;
const HOP_SECONDS: f32 = 0.004;
/// A normalized-difference dip this deep is always accepted as the period.
const DIP: f32 = 0.12;
/// Otherwise the first dip this close to the deepest one is taken, which
/// favors the true period over its multiples.
const RELATIVE: f32 = 0.09;
/// Aperiodicity allowed at a voiced onset, and while a voiced run continues.
const ONSET: f32 = 0.40;
const SUSTAIN: f32 = 0.55;
/// A longer candidate replaces one near the previous period only when the
/// near one is this much worse than the acceptance threshold.
const CONTINUITY: f32 = 0.05;
/// A shorter candidate replaces one near the previous period only when it
/// matches about as well, which corrects a run that started an octave low.
const OCTAVE_MARGIN: f32 = 0.03;
const NEAR_LOW: f32 = 0.8;
const NEAR_HIGH: f32 = 1.25;
/// Root-mean-square level below which a frame is treated as silence.
const SILENCE: f32 = 1.0e-4;
const DEFAULT_HZ: f32 = 110.0;
const MEDIAN: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Estimate {
    /// Period in samples at the full audio rate.
    pub period: f32,
    pub voiced: bool,
}

#[derive(Debug)]
pub(crate) struct Pitch {
    decimation: usize,
    phase: usize,
    filter: [Biquad; 2],
    ring: Vec<f32>,
    cursor: usize,
    filled: usize,
    countdown: usize,
    hop: usize,
    window: usize,
    min_lag: usize,
    max_lag: usize,
    frame: Vec<f32>,
    difference: Vec<f32>,
    recent: [f32; MEDIAN],
    lag: f32,
    default_lag: f32,
    estimate: Estimate,
}

impl Pitch {
    pub(crate) fn new(rate: f32) -> Self {
        let decimation = index(rate / ANALYSIS_HZ).max(1);
        let analysis_rate = rate / real(decimation);
        let window = index((analysis_rate * WINDOW_SECONDS).ceil());
        let max_lag = index((analysis_rate / MIN_HZ).ceil());
        let min_lag = index(analysis_rate / MAX_HZ).max(2);
        let hop = index(analysis_rate * HOP_SECONDS).max(1);
        let mut filter = [Biquad::identity(); 2];
        for (section, q) in filter.iter_mut().zip(BUTTERWORTH_Q) {
            section.low_pass(LOWPASS_HZ, q, rate);
        }
        let default_lag = analysis_rate / DEFAULT_HZ;
        Self {
            decimation,
            phase: 0,
            filter,
            ring: vec![0.0; window + max_lag],
            cursor: 0,
            filled: 0,
            countdown: hop,
            hop,
            window,
            min_lag,
            max_lag,
            frame: vec![0.0; window + max_lag],
            difference: vec![1.0; max_lag + 2],
            recent: [default_lag; MEDIAN],
            lag: default_lag,
            default_lag,
            estimate: Estimate {
                period: default_lag * real(decimation),
                voiced: false,
            },
        }
    }

    pub(crate) fn reset(&mut self) {
        self.phase = 0;
        for section in &mut self.filter {
            section.reset();
        }
        self.ring.fill(0.0);
        self.cursor = 0;
        self.filled = 0;
        self.countdown = self.hop;
        self.recent = [self.default_lag; MEDIAN];
        self.lag = self.default_lag;
        self.estimate = Estimate {
            period: self.default_lag * real(self.decimation),
            voiced: false,
        };
    }

    /// Longest period the analysis reports, in full-rate samples.
    pub(crate) fn max_period(rate: f32) -> f32 {
        rate / MIN_HZ
    }

    /// How far behind the newest sample a fresh estimate is centered, in
    /// full-rate samples, for the given period.
    pub(crate) fn lookback(rate: f32, period: f32) -> f32 {
        f32::midpoint(rate * WINDOW_SECONDS, period)
    }

    pub(crate) fn tick(&mut self, sample: f32) -> Estimate {
        let mut filtered = sample;
        for section in &mut self.filter {
            filtered = section.tick(filtered);
        }
        self.phase += 1;
        if self.phase < self.decimation {
            return self.estimate;
        }
        self.phase = 0;
        let size = self.ring.len();
        self.ring[self.cursor] = filtered;
        self.cursor = (self.cursor + 1) % size;
        self.filled = (self.filled + 1).min(size);
        self.countdown -= 1;
        if self.countdown == 0 {
            self.countdown = self.hop;
            if self.filled == size {
                self.analyze();
            }
        }
        self.estimate
    }

    fn analyze(&mut self) {
        let tail = self.ring.len() - self.cursor;
        self.frame[..tail].copy_from_slice(&self.ring[self.cursor..]);
        self.frame[tail..].copy_from_slice(&self.ring[..self.cursor]);
        let power = self.frame.iter().map(|x| x * x).sum::<f32>() / real(self.frame.len());
        if power.sqrt() < SILENCE {
            self.estimate.voiced = false;
            return;
        }
        // Compare the newest window with earlier copies of itself, so the
        // estimate describes the most recent audio the lag allows.
        let newest = self.frame.len() - self.window;
        let window = &self.frame[newest..];
        let mut total = 0.0;
        self.difference[0] = 1.0;
        for lag in 1..=self.max_lag {
            let d: f32 = window
                .iter()
                .zip(&self.frame[newest - lag..self.frame.len() - lag])
                .map(|(a, b)| (a - b) * (a - b))
                .sum();
            total += d;
            self.difference[lag] = if total > f32::MIN_POSITIVE {
                d * real(lag) / total
            } else {
                1.0
            };
        }
        self.difference[self.max_lag + 1] = 1.0;
        let deepest = self.difference[self.best_between(self.min_lag, self.max_lag)];
        let threshold = (deepest + RELATIVE).max(DIP);
        let mut pick = self.first_dip(threshold);
        if self.estimate.voiced {
            let low = index(self.lag * NEAR_LOW).max(self.min_lag);
            let high = index((self.lag * NEAR_HIGH).ceil()).min(self.max_lag);
            if pick < low || pick > high {
                let near = self.best_between(low, high);
                let stay = if pick < low {
                    self.difference[pick] > self.difference[near] + OCTAVE_MARGIN
                } else {
                    self.difference[near] < threshold + CONTINUITY
                };
                if stay && self.difference[near] < SUSTAIN {
                    pick = near;
                }
            }
        }
        let limit = if self.estimate.voiced { SUSTAIN } else { ONSET };
        if self.difference[pick] >= limit {
            self.estimate.voiced = false;
            return;
        }
        let (before, at, after) = (
            self.difference[pick - 1],
            self.difference[pick],
            self.difference[pick + 1],
        );
        let curve = before + after - 2.0 * at;
        let offset = if curve > f32::EPSILON {
            (0.5 * (before - after) / curve).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let lag = real(pick) + offset;
        if !self.estimate.voiced {
            self.recent = [lag; MEDIAN];
        }
        self.recent.rotate_left(1);
        self.recent[MEDIAN - 1] = lag;
        let mut sorted = self.recent;
        sorted.sort_by(f32::total_cmp);
        self.lag = sorted[MEDIAN / 2];
        self.estimate = Estimate {
            period: self.lag * real(self.decimation),
            voiced: true,
        };
    }

    /// The earliest local minimum under the threshold, else the global minimum.
    fn first_dip(&self, threshold: f32) -> usize {
        let mut lag = self.min_lag;
        while lag <= self.max_lag {
            if self.difference[lag] < threshold {
                while lag < self.max_lag && self.difference[lag + 1] < self.difference[lag] {
                    lag += 1;
                }
                return lag;
            }
            lag += 1;
        }
        self.best_between(self.min_lag, self.max_lag)
    }

    fn best_between(&self, low: usize, high: usize) -> usize {
        (low..=high.max(low))
            .min_by(|&a, &b| self.difference[a].total_cmp(&self.difference[b]))
            .expect("non-empty lag range")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn track(rate: f32, signal: impl Fn(usize) -> f32, frames: usize) -> Vec<Estimate> {
        let mut pitch = Pitch::new(rate);
        (0..frames).map(|i| pitch.tick(signal(i))).collect()
    }

    fn harmonic(hz: f32, rate: f32, i: usize) -> f32 {
        let t = real(i) / rate;
        0.3 * (TAU * hz * t).sin()
            + 0.2 * (TAU * 2.0 * hz * t).sin()
            + 0.1 * (TAU * 3.0 * hz * t).sin()
    }

    #[test]
    fn steady_voices_report_their_period_at_common_rates() {
        for rate in [16_000.0, 24_000.0, 44_100.0, 48_000.0, 96_000.0] {
            for hz in [82.0, 110.0, 196.0, 330.0, 523.0, 880.0] {
                let frames = index(rate * 0.25);
                let last = track(rate, |i| harmonic(hz, rate, i), frames)[frames - 1];
                assert!(last.voiced, "{hz} Hz at {rate} Hz should be voiced");
                let measured = rate / last.period;
                assert!(
                    (measured / hz - 1.0).abs() < 0.012,
                    "{hz} Hz at {rate} Hz measured {measured}"
                );
            }
        }
    }

    #[test]
    fn noise_and_silence_are_unvoiced() {
        let mut seed = 0x1234_5678_u32;
        let mut noise = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f32::from(u16::try_from(seed >> 16).expect("upper bits")) / 32_768.0 - 1.0
        };
        let mut pitch = Pitch::new(48_000.0);
        let voiced = (0..48_000)
            .filter(|_| pitch.tick(0.3 * noise()).voiced)
            .count();
        assert!(voiced < 2400, "noise voiced for {voiced} samples");
        let quiet = track(48_000.0, |_| 0.0, 24_000);
        assert!(quiet.iter().all(|e| !e.voiced));
    }

    #[test]
    fn a_glide_is_followed_without_octave_jumps() {
        let rate = 48_000.0;
        let mut phase = 0.0_f32;
        let mut pitch = Pitch::new(rate);
        let mut worst = 0.0_f32;
        for i in 0..96_000 {
            let hz = 100.0 + 140.0 * real(i) / 96_000.0;
            phase = (phase + hz / rate).fract();
            let sample = 0.3 * (TAU * phase).sin() + 0.25 * (2.0 * TAU * phase).sin();
            let estimate = pitch.tick(sample);
            if i > 9600 {
                assert!(estimate.voiced, "glide lost voicing at {i}");
                // The analysis reports the period about 15 ms in the past.
                let reference = 100.0 + 140.0 * real(i - 720) / 96_000.0;
                worst = worst.max((rate / estimate.period / reference - 1.0).abs());
            }
        }
        assert!(worst < 0.03, "glide error {worst}");
    }
}
