//! Pitch-synchronous overlap-add voice transformer.
//!
//! Grains are cut from the performer's own waveform around pitch marks and
//! laid back down at a new spacing (pitch) and playback speed (formant). The
//! output therefore keeps a natural voice quality. With neutral settings the
//! output equals the input delayed by [`Morph::latency`].
use crate::dsp::POLYPHONY;
use crate::num::{distance, floor, index, narrow, real, slot, span, time};
use crate::pitch::{Estimate, Pitch};
use crate::preset::{Scale, Texture};
use std::f32::consts::{PI, SQRT_2};

/// Grain spacing for consonants and silence.
const UNVOICED_SECONDS: f32 = 0.004;
/// Fraction of a period searched when aligning a new mark to the waveform.
const SEARCH: f32 = 0.08;
/// Below this waveform similarity the tracked period is used unchanged.
const MIN_SIMILARITY: f32 = 0.3;
/// Preference for the tracked period when several alignments match equally.
const CENTER_BIAS: f32 = 0.02;
/// Sample rate above which the alignment search skips samples.
const SEARCH_RATE: f32 = 24_000.0;
const MARKS: usize = 256;
const GRAINS: usize = 96;
const HISTORY_SECONDS: f32 = 0.35;
/// Time constant of the speaker's average pitch, the pivot for contour.
/// Until that much voiced speech has been heard, a plain average is used.
const CENTER_SECONDS: f32 = 6.0;
const MIN_RATIO: f32 = 0.25;
const MAX_RATIO: f32 = 4.0;
pub(crate) const MIN_FORMANT: f32 = 0.5;
pub(crate) const MAX_FORMANT: f32 = 2.0;
const MAX_EMIT_PER_TICK: usize = 4;
/// Fraction of one grain spacing used to pull pulses back onto the input clock.
const RELOCK: f32 = 0.1;
/// Tolerance, in samples, when comparing pulse times with mark positions.
const TIME_SLACK: f64 = 1e-3;
/// Gravel: every other glottal pulse is weakened and pulses wander in time.
const GROWL_DEPTH: f32 = 0.8;
const GROWL_JITTER: f32 = 0.06;
const GROWL_SHIMMER: f32 = 0.2;
const SEMITONES: f32 = 12.0;
const CONCERT_A_HZ: f32 = 440.0;
const CONCERT_A_NOTE: f32 = 69.0;
const NOISE_SEED: u32 = 0x9E37_79B9;

/// Second-voice interval, level and vocal-tract scale for each texture.
const DOUBLE_RATIO: f32 = 0.991_946; // 14 cents flat
const DOUBLE_FORMANT: f32 = 0.985;
const FIFTH_RATIO: f32 = 1.498_307;
const SUB_RATIO: f32 = 0.5;
const LEAD_GAIN: f32 = 0.8;
const LAYER_GAIN: f32 = 0.6;

#[derive(Clone, Copy, Debug, Default)]
struct Mark {
    at: i64,
    voiced: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    live: bool,
    center: f64,
    source: i64,
    left: f32,
    right: f32,
    speed: f32,
    gain: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Stream {
    live: bool,
    next: f64,
    odd: bool,
}

#[derive(Clone, Copy, Debug)]
enum Drive {
    /// Follow the performer's pitch at this interval.
    Ratio(f32),
    /// Sing a played note at this frequency.
    Hz(f32),
}

#[derive(Clone, Copy, Debug)]
struct Layer {
    drive: Drive,
    gain: f32,
    formant: f32,
}

const SILENT_LAYER: Layer = Layer {
    drive: Drive::Ratio(1.0),
    gain: 0.0,
    formant: 1.0,
};

/// Per-sample voice settings resolved by the caller.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Voicing<'a> {
    /// Pitch ratio from the preset shift and the pitch wheel.
    pub ratio: f32,
    pub formant: f32,
    pub contour: f32,
    /// Current vibrato multiplier, 1.0 when vibrato is off.
    pub wobble: f32,
    pub growl: f32,
    pub tune: f32,
    pub key: u8,
    pub scale: Scale,
    pub texture: Texture,
    /// Held notes as frequency and level. Empty follows the performer.
    pub notes: &'a [(f32, f32)],
}

#[derive(Debug)]
pub(crate) struct Morph {
    rate: f32,
    input: Vec<f32>,
    mask: usize,
    clock: i64,
    marks: [Mark; MARKS],
    head: usize,
    count: usize,
    grains: [Grain; GRAINS],
    streams: [Stream; POLYPHONY],
    unvoiced: i64,
    min_period: f32,
    max_period: f32,
    stride: usize,
    center: f32,
    voiced_frames: f32,
    was_voiced: bool,
    noise: u32,
}

impl Morph {
    pub(crate) fn new(rate: f32) -> Self {
        let size = index(rate * HISTORY_SECONDS).next_power_of_two();
        let mut morph = Self {
            rate,
            input: vec![0.0; size],
            mask: size - 1,
            clock: 0,
            marks: [Mark::default(); MARKS],
            head: 0,
            count: 0,
            grains: [Grain::default(); GRAINS],
            streams: [Stream::default(); POLYPHONY],
            unvoiced: span(rate * UNVOICED_SECONDS).max(2),
            min_period: 4.0,
            max_period: Pitch::max_period(rate),
            stride: index(rate / SEARCH_RATE).max(1),
            center: 0.0,
            voiced_frames: 0.0,
            was_voiced: false,
            noise: NOISE_SEED,
        };
        morph.reset();
        morph
    }

    pub(crate) fn reset(&mut self) {
        self.input.fill(0.0);
        self.clock = 0;
        self.marks = [Mark::default(); MARKS];
        self.head = 0;
        self.count = 1;
        self.grains = [Grain::default(); GRAINS];
        self.streams = [Stream::default(); POLYPHONY];
        self.voiced_frames = 0.0;
        self.was_voiced = false;
        self.noise = NOISE_SEED;
    }

    /// Nominal delay between a spoken sample and its transformed output.
    pub(crate) fn latency(rate: f32, formant: f32) -> usize {
        // A grain needs the mark after it, which is known one searched period
        // later, and starts one stretched period before its center.
        let stretch = formant.clamp(MIN_FORMANT, MAX_FORMANT).recip();
        index((Pitch::max_period(rate) * (1.0 + SEARCH + stretch)).ceil()) + 2
    }

    /// Returns the transformed sample and the equally delayed input.
    pub(crate) fn tick(&mut self, sample: f32, estimate: Estimate, v: &Voicing) -> (f32, f32) {
        let now = self.clock;
        self.input[slot(now, self.mask)] = sample;
        let delay = Self::latency(self.rate, v.formant);
        if estimate.voiced && !self.was_voiced {
            self.rewind(now, delay, estimate.period);
        }
        self.was_voiced = estimate.voiced;
        self.place_mark(now, estimate);
        let (layers, count) = layers(v);
        for (i, stream) in self.streams.iter_mut().enumerate() {
            let wanted = i < count;
            if wanted && !stream.live {
                // Lead in by one consonant grain so the first window opens from zero.
                stream.next = time(now + 2 * self.unvoiced);
                stream.odd = false;
            }
            stream.live = wanted;
        }
        let level = if v.notes.is_empty() {
            1.0
        } else {
            v.notes.iter().fold(0.0_f32, |a, n| a.max(n.1))
        };
        for (i, layer) in layers.iter().enumerate().take(count) {
            self.emit(i, layer, level, now, delay, v);
        }
        let wet = self.render(now);
        let dry = self.input[slot(now - i64::try_from(delay).expect("short delay"), self.mask)];
        self.clock += 1;
        (wet, dry)
    }

    /// The input sample written `behind` frames before the newest one.
    pub(crate) fn tap(&self, behind: usize) -> f32 {
        let behind = i64::try_from(behind).expect("short delay");
        self.input[slot(self.clock - 1 - behind, self.mask)]
    }

    fn mark(&self, number: usize) -> Mark {
        self.marks[number % MARKS]
    }

    fn newest(&self) -> usize {
        self.head
    }

    fn oldest(&self) -> usize {
        self.head + 1 - self.count
    }

    fn push(&mut self, at: i64, voiced: bool) {
        self.head += 1;
        self.marks[self.head % MARKS] = Mark { at, voiced };
        self.count = (self.count + 1).min(MARKS);
    }

    /// Voicing is detected a little after it starts. Marks placed since the
    /// analyzed moment, and not yet used by any voice, are laid out again
    /// with the detected period so the start of the word is shifted too.
    fn rewind(&mut self, now: i64, delay: usize, period: f32) {
        let used = self
            .streams
            .iter()
            .filter(|stream| stream.live)
            .map(|stream| floor(stream.next - f64::from(real(delay))) + 1)
            .max()
            .unwrap_or(now);
        let from = used.max(now - span(Pitch::lookback(self.rate, period)));
        while self.count > 2 && self.mark(self.newest()).at > from {
            self.head -= 1;
            self.count -= 1;
        }
    }

    fn place_mark(&mut self, now: i64, estimate: Estimate) {
        let last = self.mark(self.newest()).at;
        if estimate.voiced {
            let period = estimate.period.clamp(self.min_period, self.max_period);
            if now > last + span(period * (1.0 + SEARCH)) {
                let step = self.align(last, period);
                self.push(last + step, true);
                let pitch = (self.rate / distance(step)).log2();
                self.voiced_frames =
                    (self.voiced_frames + distance(step)).min(CENTER_SECONDS * self.rate);
                self.center += (pitch - self.center) * distance(step) / self.voiced_frames;
            }
        } else if now >= last + self.unvoiced {
            self.push(last + self.unvoiced, false);
        }
    }

    /// Distance to the next mark: the tracked period, nudged to where the
    /// waveform best repeats the cycle that ended at the previous mark.
    fn align(&self, last: i64, period: f32) -> i64 {
        let base = span(period).max(2);
        let reach = span(period * SEARCH).max(1);
        let stride = i64::try_from(self.stride).expect("small stride");
        let score = |tau: i64| {
            let (mut dot, mut a2, mut b2) = (0.0_f32, 0.0_f32, 0.0_f32);
            let mut j = 0;
            while j < base {
                let a = self.input[slot(last - j, self.mask)];
                let b = self.input[slot(last + tau - j, self.mask)];
                dot += a * b;
                a2 += a * a;
                b2 += b * b;
                j += stride;
            }
            dot / (a2 * b2).sqrt().max(f32::MIN_POSITIVE)
                - CENTER_BIAS * distance((tau - base).abs()) / distance(reach)
        };
        let mut best = (base, score(base));
        let mut tau = base - reach;
        while tau <= base + reach {
            let s = score(tau);
            if s > best.1 {
                best = (tau, s);
            }
            tau += stride;
        }
        // Refine around the coarse winner, inside the range already heard.
        let low = (best.0 - stride + 1).max(base - reach);
        let high = (best.0 + stride - 1).min(base + reach);
        for tau in low..=high {
            let s = score(tau);
            if s > best.1 {
                best = (tau, s);
            }
        }
        if best.1 < MIN_SIMILARITY {
            base
        } else {
            best.0.max(2)
        }
    }

    /// The mark at or before an input time, once the mark after it is known.
    fn select(&self, at: f64) -> Option<usize> {
        if self.count < 3 || time(self.mark(self.newest()).at) <= at + TIME_SLACK {
            return None;
        }
        let first = self.oldest() + 1;
        let mut number = self.newest() - 1;
        while number > first && time(self.mark(number).at) > at + TIME_SLACK {
            number -= 1;
        }
        Some(number)
    }

    fn random(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        f32::from(u16::try_from(self.noise >> 16).expect("upper 16 bits")) / 32_768.0 - 1.0
    }

    fn emit(
        &mut self,
        number: usize,
        layer: &Layer,
        level: f32,
        now: i64,
        delay: usize,
        v: &Voicing,
    ) {
        let delay = real(delay);
        for _ in 0..MAX_EMIT_PER_TICK {
            let stream = self.streams[number];
            let Some(chosen) = self.select(stream.next - f64::from(delay)) else {
                return;
            };
            let mark = self.mark(chosen);
            let before = distance(mark.at - self.mark(chosen - 1).at);
            let after = distance(self.mark(chosen + 1).at - mark.at);
            let formant = (v.formant * layer.formant).clamp(MIN_FORMANT, MAX_FORMANT);
            // Voiced grains keep two full periods and change length with the
            // formant. Consonant grains keep their spacing so they still sum
            // to a constant, and read a wider or narrower slice instead.
            let (left, right) = if mark.voiced {
                (before / formant, after / formant)
            } else {
                (before, after)
            };
            let wait = narrow(stream.next - time(now));
            if wait > left {
                return;
            }
            let (ratio, mut gain) = if mark.voiced {
                let hz = self.rate / after;
                let target = match layer.drive {
                    Drive::Hz(note) => note,
                    Drive::Ratio(interval) => {
                        let sway = ((hz.log2() - self.center) * (v.contour - 1.0)).exp2();
                        let natural = hz * v.ratio * interval * sway * v.wobble;
                        retune(natural, v.tune, v.key, v.scale)
                    }
                };
                let ratio = (target / hz).clamp(MIN_RATIO, MAX_RATIO);
                (ratio, layer.gain * (formant / ratio).sqrt())
            } else if number == 0 {
                (1.0, level)
            } else {
                // Extra voices share the lead voice's consonants.
                (1.0, 0.0)
            };
            let mut spacing = after / ratio;
            let rough = mark.voiced && v.growl > 0.0;
            if rough {
                if stream.odd {
                    gain *= 1.0 - GROWL_DEPTH * v.growl;
                }
                gain *= 1.0 + GROWL_SHIMMER * v.growl * self.random();
                spacing *= 1.0 + GROWL_JITTER * v.growl * self.random();
            }
            if gain > 0.0 {
                if let Some(free) = self.grains.iter_mut().find(|g| !g.live) {
                    *free = Grain {
                        live: true,
                        center: stream.next,
                        source: mark.at,
                        left: left.min(wait).max(1.0),
                        right: right.max(1.0),
                        speed: formant,
                        gain,
                    };
                }
            }
            // Unshifted pulses drift back onto the input clock, so neutral
            // settings reproduce the input and consonants stay in time.
            let locked = time(self.mark(chosen + 1).at) + f64::from(delay);
            let stream = &mut self.streams[number];
            let free = stream.next + f64::from(spacing.max(1.0));
            let pull = f64::from(RELOCK * spacing);
            stream.next = if ratio.to_bits() != 1.0_f32.to_bits() || rough {
                free
            } else if (free - locked).abs() <= pull {
                locked
            } else {
                free - pull.copysign(free - locked)
            };
            stream.odd = !stream.odd;
        }
    }

    fn render(&mut self, now: i64) -> f32 {
        let at = time(now);
        let mut out = 0.0;
        for i in 0..GRAINS {
            let grain = self.grains[i];
            if !grain.live {
                continue;
            }
            let offset = narrow(at - grain.center);
            if offset >= grain.right {
                self.grains[i].live = false;
                continue;
            }
            if offset <= -grain.left {
                continue;
            }
            let half = if offset < 0.0 {
                grain.left
            } else {
                grain.right
            };
            let window = f32::midpoint(1.0, (PI * offset / half).cos());
            let position = time(grain.source) + f64::from(offset * grain.speed);
            out += grain.gain * window * self.read(position, now);
        }
        out
    }

    /// Four-point Hermite read. Whole positions return the stored sample.
    fn read(&self, position: f64, now: i64) -> f32 {
        let whole = floor(position).min(now);
        let fraction = narrow(position - time(whole)).clamp(0.0, 1.0);
        let at = |offset: i64| self.input[slot((whole + offset).min(now), self.mask)];
        let x1 = at(0);
        if fraction <= 0.0 {
            return x1;
        }
        let (x0, x2, x3) = (at(-1), at(1), at(2));
        let c1 = 0.5 * (x2 - x0);
        let c2 = x0 - 2.5 * x1 + 2.0 * x2 - 0.5 * x3;
        let c3 = 0.5 * (x3 - x0) + 1.5 * (x1 - x2);
        ((c3 * fraction + c2) * fraction + c1) * fraction + x1
    }
}

fn layers(v: &Voicing) -> ([Layer; POLYPHONY], usize) {
    let mut layers = [SILENT_LAYER; POLYPHONY];
    if !v.notes.is_empty() {
        let count = v.notes.len().min(POLYPHONY);
        let balance = real(count).sqrt().recip();
        for (layer, &(hz, gain)) in layers.iter_mut().zip(v.notes) {
            *layer = Layer {
                drive: Drive::Hz(hz),
                gain: gain * balance,
                formant: 1.0,
            };
        }
        return (layers, count);
    }
    let second = match v.texture {
        Texture::Solo | Texture::Breath => None,
        Texture::Double => Some((DOUBLE_RATIO, DOUBLE_FORMANT)),
        Texture::Fifth => Some((FIFTH_RATIO, 1.0)),
        Texture::Sub => Some((SUB_RATIO, 1.0)),
        Texture::Ring => Some((SQRT_2, 1.0)),
    };
    let lead = Layer {
        drive: Drive::Ratio(1.0),
        gain: 1.0,
        formant: 1.0,
    };
    match second {
        None => {
            layers[0] = lead;
            (layers, 1)
        }
        Some((interval, formant)) => {
            layers[0] = Layer {
                gain: LEAD_GAIN,
                ..lead
            };
            layers[1] = Layer {
                drive: Drive::Ratio(interval),
                gain: LAYER_GAIN,
                formant,
            };
            (layers, 2)
        }
    }
}

/// Pull a frequency toward the nearest note of a scale.
fn retune(hz: f32, strength: f32, key: u8, scale: Scale) -> f32 {
    if strength <= 0.0 {
        return hz;
    }
    let note = CONCERT_A_NOTE + SEMITONES * (hz / CONCERT_A_HZ).log2();
    let degrees = scale.degrees();
    let base = note.floor();
    let nearest = (-6..=7_i8)
        .map(|step| base + f32::from(step))
        .filter(|candidate| {
            let degree = (candidate - f32::from(key)).rem_euclid(SEMITONES);
            degrees.iter().any(|&d| (f32::from(d) - degree).abs() < 0.5)
        })
        .min_by(|a, b| (a - note).abs().total_cmp(&(b - note).abs()))
        .unwrap_or(note);
    let corrected = note + strength * (nearest - note);
    CONCERT_A_HZ * ((corrected - CONCERT_A_NOTE) / SEMITONES).exp2()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::f32::consts::TAU;

    const RATE: f32 = 48_000.0;

    /// Glottal pulses through three vowel resonances, with breath noise.
    pub(crate) fn vowel(frames: usize, pitch: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut phase = 0.0_f32;
        let mut seed = 0x1357_9BDF_u32;
        let formants = [(700.0, 90.0), (1220.0, 110.0), (2600.0, 160.0)];
        let mut state = [[0.0_f32; 2]; 3];
        let mut out = Vec::with_capacity(frames);
        for i in 0..frames {
            let hz = pitch(real(i) / RATE);
            phase += hz / RATE;
            let pulse = if phase >= 1.0 {
                phase -= 1.0;
                1.0
            } else {
                0.0
            };
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let breath = f32::from(u16::try_from(seed >> 16).expect("upper bits")) / 32_768.0 - 1.0;
            let source = pulse + 0.002 * breath;
            let mut sum = 0.0;
            for (memory, (center, width)) in state.iter_mut().zip(formants) {
                let radius = (-PI * width / RATE).exp();
                let y = source + 2.0 * radius * (TAU * center / RATE).cos() * memory[0]
                    - radius * radius * memory[1];
                memory[1] = memory[0];
                memory[0] = y;
                sum += y;
            }
            out.push(sum * 0.05);
        }
        out
    }

    fn neutral() -> Voicing<'static> {
        Voicing {
            ratio: 1.0,
            formant: 1.0,
            contour: 1.0,
            wobble: 1.0,
            growl: 0.0,
            tune: 0.0,
            key: 0,
            scale: Scale::Chromatic,
            texture: Texture::Solo,
            notes: &[],
        }
    }

    fn run(input: &[f32], v: &Voicing) -> Vec<f32> {
        let mut pitch = Pitch::new(RATE);
        let mut morph = Morph::new(RATE);
        input
            .iter()
            .map(|&x| morph.tick(x, pitch.tick(x), v).0)
            .collect()
    }

    /// Repetition rate between 60 and 450 Hz, measured on a low-passed copy
    /// so vowel resonances cannot pass for the pitch.
    pub(crate) fn fundamental(samples: &[f32]) -> f32 {
        let smooth = -(-TAU * 300.0 / RATE).exp_m1();
        let (mut one, mut two) = (0.0_f32, 0.0_f32);
        let samples: Vec<f32> = samples
            .iter()
            .map(|&x| {
                one += smooth * (x - one);
                two += smooth * (one - two);
                two
            })
            .collect();
        let size = 4096.min(samples.len() / 2);
        let (low, high) = (index(RATE / 450.0), index(RATE / 60.0));
        let energy: f32 = samples[..size].iter().map(|x| x * x).sum();
        let mut scores = vec![0.0; high + 2];
        for (lag, score) in scores.iter_mut().enumerate().take(high + 1).skip(low) {
            let dot: f32 = samples[..size]
                .iter()
                .zip(&samples[lag..lag + size])
                .map(|(a, b)| a * b)
                .sum();
            let shifted: f32 = samples[lag..lag + size].iter().map(|x| x * x).sum();
            *score = dot / (energy * shifted).sqrt().max(f32::MIN_POSITIVE);
        }
        // The first strong peak, so a subharmonic cannot win.
        let top = scores[low..=high].iter().fold(f32::MIN, |a, &b| a.max(b));
        let best = (low + 1..high)
            .find(|&lag| {
                scores[lag] > 0.9 * top
                    && scores[lag] >= scores[lag - 1]
                    && scores[lag] >= scores[lag + 1]
            })
            .expect("a periodic test signal");
        let (before, at, after) = (scores[best - 1], scores[best], scores[best + 1]);
        let curve = before + after - 2.0 * at;
        let offset = if curve.abs() > f32::EPSILON {
            0.5 * (before - after) / curve
        } else {
            0.0
        };
        RATE / (real(best) + offset)
    }

    /// Power in dB of six speech bands whose edges are multiplied by `scale`.
    fn bands(samples: &[f32], hz: f32, scale: f32) -> Vec<f32> {
        const EDGES: [f32; 7] = [200.0, 500.0, 900.0, 1400.0, 2000.0, 2700.0, 3400.0];
        EDGES
            .windows(2)
            .map(|edge| {
                let power: f32 = (1..400_usize)
                    .map(|k| hz * real(k))
                    .take_while(|&f| f < edge[1] * scale)
                    .filter(|&f| f >= edge[0] * scale)
                    .map(|f| {
                        let step = TAU * f / RATE;
                        let (mut re, mut im) = (0.0_f32, 0.0_f32);
                        for (i, x) in samples.iter().enumerate() {
                            re += x * (step * real(i)).cos();
                            im += x * (step * real(i)).sin();
                        }
                        re * re + im * im
                    })
                    .sum();
                10.0 * power.max(f32::MIN_POSITIVE).log10()
            })
            .collect()
    }

    /// Root-mean-square difference in dB between the output's band levels
    /// and the input's, with the output bands moved by `scale`.
    fn envelope_error(input: &[f32], in_hz: f32, output: &[f32], out_hz: f32, scale: f32) -> f32 {
        let source = bands(input, in_hz, 1.0);
        let result = bands(output, out_hz, scale);
        // Pitch and formant changes rescale the whole voice, so compare shapes.
        let count = real(source.len());
        let offset = result.iter().zip(&source).map(|(a, b)| a - b).sum::<f32>() / count;
        (result
            .iter()
            .zip(&source)
            .map(|(a, b)| (a - b - offset).powi(2))
            .sum::<f32>()
            / count)
            .sqrt()
    }

    #[test]
    fn neutral_settings_reproduce_the_input_after_the_stated_delay() {
        // Voiced, silent and noisy stretches exercise every grain type.
        let mut input = vowel(48_000, |t| 118.0 + 30.0 * t);
        for sample in &mut input[14_000..18_000] {
            *sample = 0.0;
        }
        let mut seed = 0xACE1_u32;
        for sample in &mut input[30_000..34_000] {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            *sample =
                0.2 * (f32::from(u16::try_from(seed >> 16).expect("upper bits")) / 32_768.0 - 1.0);
        }
        let output = run(&input, &neutral());
        let delay = Morph::latency(RATE, 1.0);
        let worst = (9600..input.len() - delay)
            .map(|i| (output[i + delay] - input[i]).abs())
            .fold(0.0_f32, f32::max);
        assert!(worst < 2e-4, "neutral morph changed the voice by {worst}");
    }

    #[test]
    fn pitch_moves_without_moving_the_vowel() {
        let input = vowel(48_000, |_| 120.0);
        for (semitones, expected) in [(5.0_f32, 160.18), (-5.0, 89.9), (-8.0, 75.6)] {
            let v = Voicing {
                ratio: (semitones / SEMITONES).exp2(),
                ..neutral()
            };
            let output = run(&input, &v);
            let measured = fundamental(&output[24_000..]);
            assert!(
                (measured / expected - 1.0).abs() < 0.01,
                "{semitones} st gave {measured} Hz, wanted {expected}"
            );
            let (dry, wet) = (&input[24_000..40_000], &output[24_000..40_000]);
            let kept = envelope_error(dry, 120.0, wet, measured, 1.0);
            // A resampling shifter would drag the vowel along with the pitch.
            let dragged = envelope_error(dry, 120.0, wet, measured, measured / 120.0);
            assert!(
                kept < 2.5 && kept < 0.5 * dragged,
                "{semitones} st reshaped the vowel: {kept} dB in place, {dragged} dB dragged"
            );
        }
    }

    #[test]
    fn formant_moves_without_moving_the_pitch() {
        let input = vowel(48_000, |_| 120.0);
        for scale in [0.8_f32, 1.25] {
            let v = Voicing {
                formant: scale,
                ..neutral()
            };
            let output = run(&input, &v);
            let measured = fundamental(&output[24_000..]);
            assert!(
                (measured / 120.0 - 1.0).abs() < 0.005,
                "formant {scale} changed the pitch to {measured} Hz"
            );
            let moved = envelope_error(
                &input[24_000..40_000],
                120.0,
                &output[24_000..40_000],
                120.0,
                scale,
            );
            let unmoved = envelope_error(
                &input[24_000..40_000],
                120.0,
                &output[24_000..40_000],
                120.0,
                1.0,
            );
            assert!(moved < 2.5, "formant {scale} envelope error {moved} dB");
            assert!(
                unmoved > 1.5 * moved,
                "formant {scale} left the vowel in place ({unmoved} dB vs {moved} dB)"
            );
        }
    }

    #[test]
    fn played_notes_set_the_sung_pitch_and_chords_sound_together() {
        let input = vowel(48_000, |t| 110.0 + 25.0 * t);
        let single = [(220.0_f32, 1.0_f32)];
        let output = run(
            &input,
            &Voicing {
                notes: &single,
                ..neutral()
            },
        );
        let measured = fundamental(&output[24_000..]);
        assert!((measured / 220.0 - 1.0).abs() < 0.01, "sang {measured} Hz");
        let chord = [(220.0_f32, 1.0_f32), (329.63, 1.0)];
        let output = run(
            &input,
            &Voicing {
                notes: &chord,
                ..neutral()
            },
        );
        let tone = |hz: f32| {
            let step = TAU * hz / RATE;
            let (mut re, mut im) = (0.0_f32, 0.0_f32);
            for (i, x) in output[24_000..].iter().enumerate() {
                re += x * (step * real(i)).cos();
                im += x * (step * real(i)).sin();
            }
            re.hypot(im)
        };
        for hz in [220.0, 329.63] {
            assert!(tone(hz) > 6.0 * tone(hz + 17.0), "chord is missing {hz} Hz");
        }
    }

    #[test]
    fn contour_flattens_and_exaggerates_intonation() {
        // Intonation swinging three semitones either side of 130 Hz.
        let input = vowel(144_000, |t| 130.0 * (0.25 * (TAU * 1.5 * t).sin()).exp2());
        let range = |contour: f32| {
            let output = run(
                &input,
                &Voicing {
                    contour,
                    ..neutral()
                },
            );
            let pitches: Vec<f32> = (0..32)
                .map(|i| {
                    let start = 72_000 + i * 2000;
                    fundamental(&output[start..start + 5000])
                })
                .collect();
            let high = pitches.iter().fold(f32::MIN, |a, &b| a.max(b));
            let low = pitches.iter().fold(f32::MAX, |a, &b| a.min(b));
            SEMITONES * (high / low).log2()
        };
        let natural = range(1.0);
        let flat = range(0.0);
        let wide = range(2.0);
        assert!(
            (5.0..7.0).contains(&natural),
            "test voice spans {natural} semitones"
        );
        assert!(
            flat < 0.2 * natural,
            "monotone still spans {flat} semitones"
        );
        assert!(
            wide > 1.7 * natural && wide < 2.3 * natural,
            "doubled intonation spans {wide} semitones against {natural}"
        );
    }

    #[test]
    fn hard_tune_snaps_to_the_scale() {
        // 226 Hz sits between A3 (220.00) and A sharp 3 (233.08).
        let input = vowel(48_000, |_| 226.0);
        let tuned = |scale, key| {
            let output = run(
                &input,
                &Voicing {
                    tune: 1.0,
                    scale,
                    key,
                    ..neutral()
                },
            );
            fundamental(&output[24_000..])
        };
        let chromatic = tuned(Scale::Chromatic, 0);
        assert!(
            (chromatic / 220.0 - 1.0).abs() < 0.006,
            "chromatic {chromatic}"
        );
        // C major has no A sharp, and B flat major has no A natural... but it
        // has B flat, so the same note resolves upward in F minor's relative.
        let b_flat = tuned(Scale::Pentatonic, 10);
        assert!(
            (b_flat / 233.08 - 1.0).abs() < 0.006,
            "B flat pentatonic {b_flat}"
        );
    }

    #[test]
    fn growl_adds_a_subharmonic() {
        let input = vowel(48_000, |_| 140.0);
        let strength = |growl: f32| {
            let output = run(&input, &Voicing { growl, ..neutral() });
            let tail = &output[24_000..];
            let step = TAU * 70.0 / RATE;
            let (mut re, mut im) = (0.0_f32, 0.0_f32);
            for (i, x) in tail.iter().enumerate() {
                re += x * (step * real(i)).cos();
                im += x * (step * real(i)).sin();
            }
            re.hypot(im) / tail.iter().map(|x| x * x).sum::<f32>().sqrt()
        };
        assert!(
            strength(0.7) > 6.0 * strength(0.0),
            "growl must add energy an octave below the voice"
        );
    }

    #[test]
    fn consonant_noise_keeps_its_level_under_any_shift() {
        let mut seed = 0xBEEF_u32;
        let input: Vec<f32> = (0..48_000)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                0.2 * (f32::from(u16::try_from(seed >> 16).expect("upper bits")) / 32_768.0 - 1.0)
            })
            .collect();
        let power = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>() / real(x.len());
        for (ratio, formant) in [(1.5_f32, 1.0_f32), (0.6, 0.8), (1.0, 1.4)] {
            let output = run(
                &input,
                &Voicing {
                    ratio,
                    formant,
                    ..neutral()
                },
            );
            let change = 10.0 * (power(&output[24_000..]) / power(&input[24_000..])).log10();
            assert!(
                change.abs() < 2.5,
                "noise level moved {change} dB at ratio {ratio}, formant {formant}"
            );
        }
    }
}
