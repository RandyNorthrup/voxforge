/// A short YIN difference window at a fixed analysis rate. Keep the last
/// voiced estimate through consonants; their energy still shapes the bank.
const RATE: u16 = 6000;
const WINDOW: usize = 108;
const MIN_LAG: usize = 6;
const MAX_LAG: usize = 96;
const HISTORY: usize = WINDOW + MAX_LAG + 1;
const HOP: usize = 60;
const PERIOD_THRESHOLD: f32 = 0.16;

#[derive(Debug)]
pub(super) struct Pitch {
    history: [f32; HISTORY],
    cursor: usize,
    collected: usize,
    until_analysis: usize,
    clock: f32,
    sum: f32,
    count: u16,
    hz: f32,
}

impl Default for Pitch {
    fn default() -> Self {
        Self {
            history: [0.0; HISTORY],
            cursor: 0,
            collected: 0,
            until_analysis: HOP,
            clock: 0.0,
            sum: 0.0,
            count: 0,
            hz: super::CARRIER_HZ,
        }
    }
}

impl Pitch {
    pub(super) fn tick(&mut self, sample: f32, rate: f32) -> f32 {
        self.sum += sample;
        self.count += 1;
        self.clock += f32::from(RATE);
        if self.clock >= rate {
            self.clock -= rate;
            self.history[self.cursor] = self.sum / f32::from(self.count);
            self.cursor = (self.cursor + 1) % HISTORY;
            self.collected = (self.collected + 1).min(HISTORY);
            self.sum = 0.0;
            self.count = 0;
            self.until_analysis -= 1;
            if self.until_analysis == 0 {
                self.until_analysis = HOP;
                if self.collected == HISTORY {
                    self.estimate();
                }
            }
        }
        self.hz
    }

    fn estimate(&mut self) {
        let mut ordered = [0.0; HISTORY];
        let tail = HISTORY - self.cursor;
        ordered[..tail].copy_from_slice(&self.history[self.cursor..]);
        ordered[tail..].copy_from_slice(&self.history[..self.cursor]);
        let mut diff = [1.0; MAX_LAG + 1];
        let mut total = 0.0;
        for lag in 1..=MAX_LAG {
            let d = ordered[..WINDOW]
                .iter()
                .zip(&ordered[lag..lag + WINDOW])
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>();
            total += d;
            if total < 1e-8 {
                continue;
            }
            diff[lag] = d * f32::from(u16::try_from(lag).expect("small analysis lag")) / total;
            let prev = lag - 1;
            if prev >= MIN_LAG
                && diff[prev] < PERIOD_THRESHOLD
                && diff[prev] <= diff[lag]
                && diff[prev] < diff[prev - 1]
            {
                let curvature = diff[prev - 1] + diff[lag] - 2.0 * diff[prev];
                let fraction = if curvature > f32::EPSILON {
                    0.5 * (diff[prev - 1] - diff[lag]) / curvature
                } else {
                    0.0
                };
                let period = f32::from(u16::try_from(prev).expect("small analysis lag"))
                    + fraction.clamp(-0.5, 0.5);
                self.hz = f32::from(RATE) / period;
                return;
            }
        }
    }
}
