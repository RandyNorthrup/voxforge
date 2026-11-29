//! Tone, dynamics, lo-fi and space effects shared by every voice engine.
use crate::num::{index, real};
use crate::preset::{Engine, Preset};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

const MIN_FILTER_HZ: f32 = 10.0;
const MAX_FILTER_FRACTION: f32 = 0.45;
const DB_PER_AMPLITUDE_DECADE: f32 = 40.0;

/// Transposed direct-form II second-order filter.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub(crate) const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        let scale = a[0].recip();
        self.b0 = b[0] * scale;
        self.b1 = b[1] * scale;
        self.b2 = b[2] * scale;
        self.a1 = a[1] * scale;
        self.a2 = a[2] * scale;
    }

    fn angle(hz: f32, rate: f32) -> (f32, f32) {
        let omega = TAU * hz.clamp(MIN_FILTER_HZ, rate * MAX_FILTER_FRACTION) / rate;
        (omega.sin(), omega.cos())
    }

    pub(crate) fn low_pass(&mut self, hz: f32, q: f32, rate: f32) {
        let (sin, cos) = Self::angle(hz, rate);
        let alpha = sin / (2.0 * q);
        let edge = 1.0 - cos;
        self.set(
            [edge * 0.5, edge, edge * 0.5],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        );
    }

    pub(crate) fn high_pass(&mut self, hz: f32, q: f32, rate: f32) {
        let (sin, cos) = Self::angle(hz, rate);
        let alpha = sin / (2.0 * q);
        let edge = 1.0 + cos;
        self.set(
            [edge * 0.5, -edge, edge * 0.5],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        );
    }

    pub(crate) fn peak(&mut self, hz: f32, q: f32, db: f32, rate: f32) {
        let (sin, cos) = Self::angle(hz, rate);
        let gain = 10.0_f32.powf(db / DB_PER_AMPLITUDE_DECADE);
        let alpha = sin / (2.0 * q);
        self.set(
            [1.0 + alpha * gain, -2.0 * cos, 1.0 - alpha * gain],
            [1.0 + alpha / gain, -2.0 * cos, 1.0 - alpha / gain],
        );
    }

    fn shelf(&mut self, hz: f32, db: f32, rate: f32, high: bool) {
        let (sine, cos) = Self::angle(hz, rate);
        let gain = 10.0_f32.powf(db / DB_PER_AMPLITUDE_DECADE);
        let beta = 2.0 * gain.sqrt() * sine * FRAC_1_SQRT_2;
        // The high shelf mirrors the low shelf around the cosine term.
        let sign = if high { -1.0 } else { 1.0 };
        let (plus, minus) = (gain + 1.0, gain - 1.0);
        self.set(
            [
                gain * (plus - sign * minus * cos + beta),
                sign * 2.0 * gain * (minus - sign * plus * cos),
                gain * (plus - sign * minus * cos - beta),
            ],
            [
                plus + sign * minus * cos + beta,
                -sign * 2.0 * (minus + sign * plus * cos),
                plus + sign * minus * cos - beta,
            ],
        );
    }

    pub(crate) fn low_shelf(&mut self, hz: f32, db: f32, rate: f32) {
        self.shelf(hz, db, rate, false);
    }

    pub(crate) fn high_shelf(&mut self, hz: f32, db: f32, rate: f32) {
        self.shelf(hz, db, rate, true);
    }

    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    pub(crate) fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

const LOW_SHELF_HZ: f32 = 180.0;
const HIGH_SHELF_HZ: f32 = 4500.0;
const MID_Q: f32 = 1.4;
/// Shelf gain per unit of the brightness control on natural-voice engines.
const TILT_DB: f32 = 4.0;
pub(crate) const LOW_CUT_OFF_HZ: f32 = 20.0;
pub(crate) const HIGH_CUT_OFF_HZ: f32 = 20_000.0;
const FLAT_DB: f32 = 0.01;

/// Three-band equalizer with fourth-order band limits.
#[derive(Debug)]
pub(crate) struct Tone {
    low: Biquad,
    mid: Biquad,
    high: Biquad,
    low_cut: [Biquad; 2],
    high_cut: [Biquad; 2],
    shelves: bool,
    cut_low: bool,
    cut_high: bool,
    tuned: Option<[f32; 7]>,
}

impl Tone {
    pub(crate) fn new() -> Self {
        Self {
            low: Biquad::identity(),
            mid: Biquad::identity(),
            high: Biquad::identity(),
            low_cut: [Biquad::identity(); 2],
            high_cut: [Biquad::identity(); 2],
            shelves: false,
            cut_low: false,
            cut_high: false,
            tuned: None,
        }
    }

    pub(crate) fn reset(&mut self) {
        for filter in [&mut self.low, &mut self.mid, &mut self.high]
            .into_iter()
            .chain(&mut self.low_cut)
            .chain(&mut self.high_cut)
        {
            filter.reset();
        }
    }

    pub(crate) fn tune(&mut self, p: &Preset, rate: f32) {
        // Synthetic-carrier engines apply brightness inside the filter bank.
        let tilt = if matches!(p.engine, Engine::Morph | Engine::Vocal) {
            TILT_DB * p.band_bias
        } else {
            0.0
        };
        let low_db = p.eq_low - tilt;
        let high_db = p.eq_high + tilt;
        let key = [
            low_db,
            p.eq_mid,
            p.eq_mid_hz,
            high_db,
            p.low_cut,
            p.high_cut,
            rate,
        ];
        if self.tuned == Some(key) {
            return;
        }
        self.tuned = Some(key);
        self.shelves =
            low_db.abs() > FLAT_DB || p.eq_mid.abs() > FLAT_DB || high_db.abs() > FLAT_DB;
        self.low.low_shelf(LOW_SHELF_HZ, low_db, rate);
        self.mid.peak(p.eq_mid_hz, MID_Q, p.eq_mid, rate);
        self.high.high_shelf(HIGH_SHELF_HZ, high_db, rate);
        self.cut_low = p.low_cut > LOW_CUT_OFF_HZ;
        self.cut_high = p.high_cut < HIGH_CUT_OFF_HZ.min(rate * MAX_FILTER_FRACTION);
        // Two Butterworth sections with the fourth-order pole quality factors.
        for (filter, q) in self.low_cut.iter_mut().zip(BUTTERWORTH_Q) {
            filter.high_pass(p.low_cut, q, rate);
        }
        for (filter, q) in self.high_cut.iter_mut().zip(BUTTERWORTH_Q) {
            filter.low_pass(p.high_cut, q, rate);
        }
    }

    pub(crate) fn tick(&mut self, mut x: f32) -> f32 {
        if self.shelves {
            x = self.high.tick(self.mid.tick(self.low.tick(x)));
        }
        if self.cut_low {
            for section in &mut self.low_cut {
                x = section.tick(x);
            }
        }
        if self.cut_high {
            for section in &mut self.high_cut {
                x = section.tick(x);
            }
        }
        x
    }
}

/// Pole quality factors of a fourth-order Butterworth response.
pub(crate) const BUTTERWORTH_Q: [f32; 2] = [0.541_196_1, 1.306_563];

const ECHO_SECONDS: f32 = 1.05;
const ECHO_DAMPING: f32 = 0.35;
const ECHO_GLIDE_SECONDS: f32 = 0.06;
const MILLIS: f32 = 1000.0;

/// Feedback delay with darkened repeats. Delay changes glide like tape.
#[derive(Debug)]
pub(crate) struct Echo {
    line: Vec<f32>,
    cursor: usize,
    delay: f32,
    tone: f32,
    ringing: bool,
}

impl Echo {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            line: vec![0.0; index(rate * ECHO_SECONDS).max(4)],
            cursor: 0,
            delay: 0.0,
            tone: 0.0,
            ringing: false,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.line.fill(0.0);
        self.tone = 0.0;
        self.delay = 0.0;
        self.ringing = false;
    }

    pub(crate) fn tick(&mut self, x: f32, p: &Preset, rate: f32) -> f32 {
        if p.echo <= 0.0 {
            // Drop old repeats so they cannot return when the echo is re-enabled.
            if self.ringing {
                self.reset();
            }
            return x;
        }
        self.ringing = true;
        let size = self.line.len();
        let target = (p.echo_ms * rate / MILLIS).clamp(1.0, real(size - 2));
        if self.delay < 1.0 {
            self.delay = target;
        }
        self.delay += (target - self.delay) / (ECHO_GLIDE_SECONDS * rate);
        let whole = index(self.delay);
        let near = (self.cursor + size - whole) % size;
        let far = (near + size - 1) % size;
        let delayed = self.line[near] + self.delay.fract() * (self.line[far] - self.line[near]);
        self.tone += ECHO_DAMPING * (delayed - self.tone);
        self.line[self.cursor] = x + p.echo_feedback * self.tone;
        self.cursor = (self.cursor + 1) % size;
        x + p.echo * delayed
    }
}

const COMB_FRAMES: [f32; 8] = [
    1116.0, 1188.0, 1277.0, 1356.0, 1422.0, 1491.0, 1557.0, 1617.0,
];
const ALLPASS_FRAMES: [f32; 4] = [556.0, 441.0, 341.0, 225.0];
const TUNING_RATE: f32 = 44_100.0;
const ALLPASS_FEEDBACK: f32 = 0.5;
const ROOM_BASE: f32 = 0.70;
const ROOM_RANGE: f32 = 0.27;
/// Room size at which the send level was set.
const REFERENCE_ROOM: f32 = 0.5;
const ROOM_DAMPING: f32 = 0.28;
/// Sets the reverberant level near the direct level at a medium room size.
const REVERB_SEND: f32 = 0.045;
const DIRECT_DIP: f32 = 0.35;

#[derive(Debug)]
struct Line {
    samples: Vec<f32>,
    cursor: usize,
    store: f32,
}

impl Line {
    fn new(frames: f32, rate: f32) -> Self {
        Self {
            samples: vec![0.0; index(frames * rate / TUNING_RATE).max(1)],
            cursor: 0,
            store: 0.0,
        }
    }

    fn advance(&mut self) {
        self.cursor = (self.cursor + 1) % self.samples.len();
    }

    fn comb(&mut self, x: f32, feedback: f32) -> f32 {
        let out = self.samples[self.cursor];
        self.store = out + ROOM_DAMPING * (self.store - out);
        self.samples[self.cursor] = x + self.store * feedback;
        self.advance();
        out
    }

    fn allpass(&mut self, x: f32) -> f32 {
        let delayed = self.samples[self.cursor];
        self.samples[self.cursor] = x + delayed * ALLPASS_FEEDBACK;
        self.advance();
        delayed - x
    }

    fn clear(&mut self) {
        self.samples.fill(0.0);
        self.store = 0.0;
    }
}

/// Schroeder–Moorer room: eight damped combs into four allpass diffusers.
#[derive(Debug)]
pub(crate) struct Reverb {
    combs: Vec<Line>,
    allpasses: Vec<Line>,
    ringing: bool,
}

impl Reverb {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            combs: COMB_FRAMES.iter().map(|&f| Line::new(f, rate)).collect(),
            allpasses: ALLPASS_FRAMES.iter().map(|&f| Line::new(f, rate)).collect(),
            ringing: false,
        }
    }

    pub(crate) fn reset(&mut self) {
        for line in self.combs.iter_mut().chain(&mut self.allpasses) {
            line.clear();
        }
        self.ringing = false;
    }

    pub(crate) fn tick(&mut self, x: f32, mix: f32, room: f32) -> f32 {
        if mix <= 0.0 {
            // Drop the old tail so it cannot return when the effect is re-enabled.
            if self.ringing {
                self.reset();
            }
            return x;
        }
        self.ringing = true;
        let feedback = ROOM_BASE + ROOM_RANGE * room;
        // A longer decay stores more energy. Scale the send so the room size
        // changes the length of the tail, not its loudness.
        let reference = ROOM_BASE + ROOM_RANGE * REFERENCE_ROOM;
        let balance = ((1.0 - feedback * feedback) / (1.0 - reference * reference)).sqrt();
        let send = x * REVERB_SEND * balance;
        let mut wet: f32 = self.combs.iter_mut().map(|c| c.comb(send, feedback)).sum();
        for diffuser in &mut self.allpasses {
            wet = diffuser.allpass(wet);
        }
        x * (1.0 - DIRECT_DIP * mix) + mix * wet
    }
}

const CRUSH_FLOOR_HZ: f32 = 2600.0;
const CRUSH_FULL_BITS: f32 = 16.0;
const CRUSH_BIT_RANGE: f32 = 12.0;

/// Sample-and-hold rate reduction with coarse quantization.
#[derive(Debug, Default)]
pub(crate) struct Crusher {
    held: f32,
    phase: f32,
}

impl Crusher {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn tick(&mut self, x: f32, amount: f32, rate: f32) -> f32 {
        if amount <= 0.0 {
            return x;
        }
        let hold = (rate / CRUSH_FLOOR_HZ).max(1.0).powf(amount);
        self.phase += 1.0;
        if self.phase >= hold {
            self.phase -= hold;
            let levels = (CRUSH_FULL_BITS - CRUSH_BIT_RANGE * amount).exp2();
            self.held = (x * levels).round() / levels;
        }
        self.held
    }
}

const GATE_ATTACK_SECONDS: f32 = 0.002;
const GATE_RELEASE_SECONDS: f32 = 0.120;
const GATE_DETECT_SECONDS: f32 = 0.030;
/// The gate closes this far below the opening threshold to avoid chatter.
const GATE_HYSTERESIS: f32 = 0.6;

/// Downward gate that removes room noise between phrases.
#[derive(Debug)]
pub(crate) struct Gate {
    envelope: f32,
    gain: f32,
    open: bool,
}

impl Gate {
    pub(crate) const fn new() -> Self {
        Self {
            envelope: 0.0,
            gain: 1.0,
            open: true,
        }
    }

    pub(crate) fn reset(&mut self) {
        *self = Self::new();
    }

    /// Returns the gain for this sample. A zero threshold disables the gate.
    pub(crate) fn tick(&mut self, x: f32, threshold: f32, rate: f32) -> f32 {
        if threshold <= 0.0 {
            self.gain = 1.0;
            self.open = true;
            return 1.0;
        }
        let level = x.abs();
        if level > self.envelope {
            self.envelope = level;
        } else {
            self.envelope += (level - self.envelope) * smoothing(GATE_DETECT_SECONDS, rate);
        }
        if self.envelope >= threshold {
            self.open = true;
        } else if self.envelope < threshold * GATE_HYSTERESIS {
            self.open = false;
        }
        let (target, seconds) = if self.open {
            (1.0, GATE_ATTACK_SECONDS)
        } else {
            (0.0, GATE_RELEASE_SECONDS)
        };
        self.gain += (target - self.gain) * smoothing(seconds, rate);
        self.gain
    }
}

/// One-pole coefficient that settles within the given time.
pub(crate) fn smoothing(seconds: f32, rate: f32) -> f32 {
    -(-1.0 / (seconds * rate)).exp_m1()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|x| x * x).sum::<f32>() / real(samples.len())).sqrt()
    }

    fn sine(hz: f32, rate: f32, frames: usize) -> Vec<f32> {
        (0..frames)
            .map(|i| (TAU * hz * real(i) / rate).sin() * 0.5)
            .collect()
    }

    fn gain_at(filter: &mut Biquad, hz: f32) -> f32 {
        let input = sine(hz, 48_000.0, 24_000);
        let output: Vec<f32> = input.iter().map(|&x| filter.tick(x)).collect();
        rms(&output[12_000..]) / rms(&input[12_000..])
    }

    #[test]
    fn shelves_and_peak_hit_their_gain_and_leave_the_far_band_alone() {
        let mut low = Biquad::identity();
        low.low_shelf(180.0, 6.0, 48_000.0);
        assert!((gain_at(&mut low, 40.0) - 2.0).abs() < 0.1);
        low.reset();
        assert!((gain_at(&mut low, 6000.0) - 1.0).abs() < 0.03);
        let mut high = Biquad::identity();
        high.high_shelf(4500.0, -6.0, 48_000.0);
        assert!((gain_at(&mut high, 15_000.0) - 0.5).abs() < 0.05);
        high.reset();
        assert!((gain_at(&mut high, 200.0) - 1.0).abs() < 0.03);
        let mut mid = Biquad::identity();
        mid.peak(1200.0, MID_Q, 6.0, 48_000.0);
        assert!((gain_at(&mut mid, 1200.0) - 2.0).abs() < 0.05);
    }

    #[test]
    fn band_limits_cut_outside_a_telephone_band() {
        let preset = Preset {
            low_cut: 300.0,
            high_cut: 3400.0,
            ..Preset::neutral()
        };
        let measure = |hz: f32| {
            let mut tone = Tone::new();
            tone.tune(&preset, 48_000.0);
            let input = sine(hz, 48_000.0, 24_000);
            let output: Vec<f32> = input.iter().map(|&x| tone.tick(x)).collect();
            rms(&output[12_000..]) / rms(&input[12_000..])
        };
        assert!(measure(1000.0) > 0.9);
        assert!(measure(75.0) < 0.01);
        assert!(measure(13_600.0) < 0.01);
    }

    #[test]
    fn echo_repeats_at_the_set_time_and_decays() {
        let preset = Preset {
            echo: 1.0,
            echo_ms: 100.0,
            echo_feedback: 0.5,
            ..Preset::neutral()
        };
        let mut echo = Echo::new(48_000.0);
        let mut output = vec![0.0; 16_000];
        for (i, out) in output.iter_mut().enumerate() {
            *out = echo.tick(if i == 0 { 1.0 } else { 0.0 }, &preset, 48_000.0);
        }
        let peak =
            |from: usize, to: usize| output[from..to].iter().fold(0.0_f32, |a, x| a.max(x.abs()));
        assert!(peak(4700, 4900) > 0.5, "first repeat missing");
        assert!(peak(9500, 9700) > 0.05, "second repeat missing");
        assert!(
            peak(9500, 9700) < peak(4700, 4900) * 0.6,
            "repeats must decay"
        );
        assert!(peak(100, 4600) < 1e-4, "no sound before the delay time");
    }

    #[test]
    fn reverb_adds_a_decaying_tail_and_clears_when_disabled() {
        let mut room = Reverb::new(48_000.0);
        let mut output = vec![0.0; 48_000];
        for (i, out) in output.iter_mut().enumerate() {
            let burst = if i < 2400 { 0.5 } else { 0.0 };
            *out = room.tick(burst, 1.0, 0.8);
        }
        let early = rms(&output[4800..9600]);
        let late = rms(&output[38_400..]);
        assert!(early > 0.005, "tail too quiet: {early}");
        assert!(late < early * 0.5, "tail must decay");
        assert!(room.tick(0.0, 0.0, 0.8).abs() < f32::EPSILON);
        assert!(
            room.tick(0.0, 1.0, 0.8).abs() < 1e-9,
            "stale tail returned after re-enabling"
        );
    }

    #[test]
    fn reverb_level_sits_near_the_direct_level() {
        let mut room = Reverb::new(48_000.0);
        let mut noise = 0x2545_F491_u32;
        let mut dry = Vec::new();
        let mut wet = Vec::new();
        for _ in 0..96_000 {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let x = f32::from(u16::try_from(noise >> 16).expect("upper bits")) / 32_768.0 - 1.0;
            dry.push(x * 0.25);
            wet.push(room.tick(x * 0.25, 1.0, 0.5) - x * 0.25 * (1.0 - DIRECT_DIP));
        }
        let ratio = rms(&wet[48_000..]) / rms(&dry[48_000..]);
        assert!((0.4..1.6).contains(&ratio), "wet/dry ratio {ratio}");
    }

    #[test]
    fn crusher_reduces_resolution_only_when_enabled() {
        let input = sine(440.0, 48_000.0, 4800);
        let mut crusher = Crusher::default();
        let untouched: Vec<f32> = input
            .iter()
            .map(|&x| crusher.tick(x, 0.0, 48_000.0))
            .collect();
        assert!(untouched
            .iter()
            .zip(&input)
            .all(|(a, b)| a.to_bits() == b.to_bits()));
        let reduced: Vec<f32> = input
            .iter()
            .map(|&x| crusher.tick(x, 1.0, 48_000.0))
            .collect();
        let steps = reduced
            .windows(2)
            .filter(|w| w[0].to_bits() != w[1].to_bits())
            .count();
        assert!(
            steps < 400,
            "full crush must hold samples, saw {steps} changes"
        );
    }

    #[test]
    fn gate_closes_on_room_noise_and_opens_for_speech() {
        let mut gate = Gate::new();
        let mut gain = 1.0;
        for _ in 0..24_000 {
            gain = gate.tick(0.002, 0.02, 48_000.0);
        }
        assert!(gain < 0.02, "noise must close the gate, gain {gain}");
        for _ in 0..960 {
            gain = gate.tick(0.3, 0.02, 48_000.0);
        }
        assert!(gain > 0.98, "speech must reopen the gate, gain {gain}");
        assert!((gate.tick(0.0001, 0.0, 48_000.0) - 1.0).abs() < f32::EPSILON);
    }
}
