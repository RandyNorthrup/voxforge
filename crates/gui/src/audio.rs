use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, DeviceId, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, RwLock};
use voxforge_dsp::{Preset, Vocoder};

const BLOCK: usize = 256;
const PREFILL_MS: u32 = 16;
const BUFFER_MS: u32 = 100;
const MILLIS: u32 = 1000;
const MAX_CLOCK_CORRECTION: f64 = 0.002;

#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub id: DeviceId,
    pub name: String,
}

impl Endpoint {
    fn read(device: &Device) -> Result<Self, cpal::Error> {
        Ok(Self {
            id: device.id()?,
            name: device.description()?.name().to_owned(),
        })
    }
}

#[derive(Default)]
pub struct Devices {
    pub inputs: Vec<Endpoint>,
    pub outputs: Vec<Endpoint>,
    pub default_input: Option<DeviceId>,
    pub default_output: Option<DeviceId>,
}

impl Devices {
    pub fn scan() -> Result<Self, cpal::Error> {
        let host = cpal::default_host();
        let mut devices = Self {
            default_input: host.default_input_device().map(|d| d.id()).transpose()?,
            default_output: host.default_output_device().map(|d| d.id()).transpose()?,
            ..Self::default()
        };
        for device in host.devices()? {
            let desc = device.description()?;
            let endpoint = Endpoint::read(&device)?;
            if desc.supports_input() {
                devices.inputs.push(endpoint.clone());
            }
            if desc.supports_output() {
                devices.outputs.push(endpoint);
            }
        }
        Ok(devices)
    }

    pub fn recording_cable(&self) -> Option<&Endpoint> {
        self.outputs
            .iter()
            .find(|d| d.name.to_ascii_lowercase().starts_with("cable input"))
    }
}

#[derive(Default)]
pub struct Meters {
    input: AtomicU32,
    output: AtomicU32,
    dropouts: AtomicU32,
}

impl Meters {
    pub fn peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.input.swap(0, Ordering::Relaxed)),
            f32::from_bits(self.output.swap(0, Ordering::Relaxed)),
        )
    }

    pub fn dropouts(&self) -> u32 {
        self.dropouts.load(Ordering::Relaxed)
    }
}

// Resample between independent capture/playback clocks. Only the reader
// advances its cursor. A short prefill absorbs normal callback jitter.
struct Playback {
    samples: Consumer<f32>,
    prefill: usize,
    ratio: f64,
    fraction: f64,
    pair: Option<(f32, f32)>,
}

impl Playback {
    fn new(samples: Consumer<f32>, input_rate: u32, output_rate: u32) -> Self {
        Self {
            samples,
            prefill: frames_for_ms(input_rate, PREFILL_MS).max(2),
            ratio: f64::from(input_rate) / f64::from(output_rate),
            fraction: 0.0,
            pair: None,
        }
    }

    fn render<T: Sample + FromSample<f32>>(
        &mut self,
        output: &mut [T],
        channels: usize,
        meters: &Meters,
    ) {
        output.fill(T::EQUILIBRIUM);
        let available = self.samples.slots();
        if self.pair.is_none() {
            if available < self.prefill {
                return;
            }
            self.pair = self.samples.pop().ok().zip(self.samples.pop().ok());
            self.fraction = 0.0;
        }
        let fill = f64::from(u32::try_from(available).expect("bounded ring capacity"));
        let target = f64::from(u32::try_from(self.prefill).expect("bounded prefill"));
        let correction = ((fill - target) / target).clamp(-1.0, 1.0) * MAX_CLOCK_CORRECTION;
        let step = self.ratio * (1.0 + correction);
        let mut peak = 0.0_f32;
        for frame in output.chunks_exact_mut(channels) {
            let Some((mut left, mut right)) = self.pair else {
                break;
            };
            #[allow(clippy::cast_possible_truncation)] // Interpolation fraction is in [0,1).
            let sample = left + (right - left) * self.fraction as f32;
            peak = peak.max(sample.abs());
            frame.fill(T::from_sample(sample));
            self.fraction += step;
            while self.fraction >= 1.0 {
                left = right;
                let Ok(next) = self.samples.pop() else {
                    self.pair = None;
                    meters.dropouts.fetch_add(1, Ordering::Relaxed);
                    break;
                };
                right = next;
                self.fraction -= 1.0;
            }
            if self.pair.is_some() {
                self.pair = Some((left, right));
            }
        }
        meters.output.fetch_max(peak.to_bits(), Ordering::Relaxed);
    }
}

fn frames_for_ms(rate: u32, ms: u32) -> usize {
    usize::try_from(u64::from(rate) * u64::from(ms) / u64::from(MILLIS))
        .expect("audio buffer fits address space")
}

pub type Controls = Arc<RwLock<Arc<Preset>>>;

struct Voice {
    performance: Arc<crate::midi::Performance>,
    last: f32,
    transition: f32,
    anchor: f32,
    current: Arc<Preset>,
    controls: Controls,
    vocoder: Vocoder,
    rate: f32,
}

struct Capture {
    voice: Voice,
    samples: Producer<f32>,
    meters: Arc<Meters>,
    channel_count: u16,
}

impl Voice {
    fn process(&mut self, mono: &[f32], wet: &mut [f32]) {
        if let Ok(next) = self.controls.try_read() {
            if !Arc::ptr_eq(&next, &self.current) {
                self.anchor = self.last;
                self.transition = 1.0;
            }
            if next.name != self.current.name || next.engine != self.current.engine {
                self.vocoder.reset();
            }
            self.current = Arc::clone(&next);
        }
        self.vocoder.set_keys(self.performance.keys());
        self.vocoder
            .process_block(mono, wet, &self.current, self.rate);
        // Bridge discontinuities at preset/control changes over five milliseconds.
        let fade_step = 1.0 / (0.005 * self.rate);
        for out in wet {
            if self.transition > 0.0 {
                *out += self.transition * (self.anchor - *out);
                self.transition = (self.transition - fade_step).max(0.0);
            }
            self.last = *out;
        }
    }
}

impl Capture {
    fn process<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        let channels = usize::from(self.channel_count);
        let mut peak = 0.0_f32;
        let mut overrun = false;
        let mut mono = [0.0; BLOCK];
        let mut wet = [0.0; BLOCK];
        for packet in data.chunks(BLOCK * channels) {
            let count = packet.len() / channels;
            for (frame, out) in packet.chunks_exact(channels).zip(&mut mono) {
                *out = frame.iter().map(|&s| s.to_sample::<f32>()).sum::<f32>()
                    / f32::from(self.channel_count);
                peak = peak.max(out.abs());
            }
            self.voice.process(&mono[..count], &mut wet[..count]);
            for &sample in &wet[..count] {
                if self.samples.push(sample).is_err() {
                    overrun = true;
                    break;
                }
            }
        }
        self.meters
            .input
            .fetch_max(peak.to_bits(), Ordering::Relaxed);
        if overrun {
            self.meters.dropouts.fetch_add(1, Ordering::Relaxed);
        }
    }
}

const DEMO: &[u8] = include_bytes!("../../../assets/demo-24k.pcm");
const DEMO_RATE: u32 = 24_000;

struct Demo {
    voice: Voice,
    cursor: usize,
    remainder: u32,
    output_rate: u32,
}

impl Demo {
    fn next(&mut self) -> f32 {
        let frames = DEMO.len() / 2;
        let at = |index: usize| {
            let byte = 2 * (index % frames);
            f32::from(i16::from_le_bytes([DEMO[byte], DEMO[byte + 1]])) / 32768.0
        };
        #[allow(clippy::cast_precision_loss)]
        // Remainder and rate are exact at supported PCM rates.
        let mix = self.remainder as f32 / self.output_rate as f32;
        let left = at(self.cursor);
        let sample = left + mix * (at(self.cursor + 1) - left);
        self.remainder += DEMO_RATE;
        self.cursor = (self.cursor
            + usize::try_from(self.remainder / self.output_rate).expect("PCM step fits usize"))
            % frames;
        self.remainder %= self.output_rate;
        sample
    }

    fn render<T: Sample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        meters: &Meters,
    ) {
        let mut dry = [0.0; BLOCK];
        let mut wet = [0.0; BLOCK];
        let mut input_peak = 0.0_f32;
        let mut output_peak = 0.0_f32;
        for packet in data.chunks_mut(BLOCK * channels) {
            let frames = packet.len() / channels;
            for x in &mut dry[..frames] {
                *x = self.next();
                input_peak = input_peak.max(x.abs());
            }
            self.voice.process(&dry[..frames], &mut wet[..frames]);
            for (frame, &sample) in packet.chunks_exact_mut(channels).zip(&wet) {
                frame.fill(T::from_sample(sample));
                output_peak = output_peak.max(sample.abs());
            }
        }
        meters
            .input
            .fetch_max(input_peak.to_bits(), Ordering::Relaxed);
        meters
            .output
            .fetch_max(output_peak.to_bits(), Ordering::Relaxed);
    }
}

enum OutputSource {
    Microphone(Playback),
    Demo(Box<Demo>),
}

pub struct Session {
    _input: Option<Stream>,
    _output: Stream,
    pub meters: Arc<Meters>,
    pub rates: (u32, u32),
    pub events: mpsc::Receiver<(bool, String)>,
}

fn error_handler(
    side: &'static str,
    events: mpsc::Sender<(bool, String)>,
) -> impl FnMut(cpal::Error) + Send {
    move |error| {
        let fatal = !matches!(
            error.kind(),
            cpal::ErrorKind::DeviceChanged
                | cpal::ErrorKind::RealtimeDenied
                | cpal::ErrorKind::Xrun
        );
        let _ = events.send((fatal, format!("{side}: {error}")));
    }
}

fn input_stream<T: SizedSample>(
    device: &Device,
    config: StreamConfig,
    mut capture: Capture,
    events: mpsc::Sender<(bool, String)>,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    device.build_input_stream(
        config,
        move |data: &[T], _| capture.process(data),
        error_handler("Microphone", events),
        None,
    )
}

fn output_stream<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut source: OutputSource,
    meters: Arc<Meters>,
    events: mpsc::Sender<(bool, String)>,
) -> Result<Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    device.build_output_stream(
        config,
        move |data: &mut [T], _| match &mut source {
            OutputSource::Microphone(p) => p.render(data, channels, &meters),
            OutputSource::Demo(d) => d.render(data, channels, &meters),
        },
        error_handler("Destination", events),
        None,
    )
}

macro_rules! with_device_format {
    ($format:expr, $builder:ident, $($arg:expr),+) => {
        match $format {
            SampleFormat::F32 => $builder::<f32>($($arg),+),
            SampleFormat::I16 => $builder::<i16>($($arg),+),
            SampleFormat::I24 => $builder::<cpal::I24>($($arg),+),
            SampleFormat::I32 => $builder::<i32>($($arg),+),
            SampleFormat::U16 => $builder::<u16>($($arg),+),
            SampleFormat::F64 => $builder::<f64>($($arg),+),
            other => return Err(format!("Unsupported device format {other}. Choose a PCM or float device.")),
        }
    };
}

impl Session {
    pub fn start(
        input: Option<&Endpoint>,
        output: &Endpoint,
        controls: &Controls,
        performance: &Arc<crate::midi::Performance>,
    ) -> Result<Self, String> {
        let host = cpal::default_host();
        let find = |endpoint: &Endpoint| {
            host.device_by_id(&endpoint.id)
                .ok_or_else(|| format!("{} disconnected. Refresh devices.", endpoint.name))
        };
        let output_device = find(output)?;
        let dest = output_device
            .default_output_config()
            .map_err(|e| format!("Destination settings: {e}"))?;
        let output_rate = dest.sample_rate();
        let current = Arc::clone(&*controls.read().map_err(|_| "Voice controls unavailable")?);
        let make_voice = |rate: u32| {
            #[allow(clippy::cast_precision_loss)] // PCM sample rates are below 2^24.
            let rate = rate as f32;
            Voice {
                performance: Arc::clone(performance),
                last: 0.0,
                transition: 0.0,
                anchor: 0.0,
                vocoder: Vocoder::at_rate(current.bands, rate),
                current: Arc::clone(&current),
                controls: Arc::clone(controls),
                rate,
            }
        };
        let meters = Arc::new(Meters::default());
        let (tx, events) = mpsc::channel();
        let (input, source, input_rate) = if let Some(endpoint) = input {
            let device = find(endpoint)?;
            let mic = device
                .default_input_config()
                .map_err(|e| format!("Microphone settings: {e}"))?;
            let rate = mic.sample_rate();
            let (producer, consumer) =
                RingBuffer::new(frames_for_ms(rate, BUFFER_MS).max(BLOCK * 2));
            let capture = Capture {
                voice: make_voice(rate),
                samples: producer,
                meters: Arc::clone(&meters),
                channel_count: mic.channels(),
            };
            let stream = with_device_format!(
                mic.sample_format(),
                input_stream,
                &device,
                mic.into(),
                capture,
                tx.clone()
            )
            .map_err(|e| format!("Open microphone: {e}"))?;
            (
                Some(stream),
                OutputSource::Microphone(Playback::new(consumer, rate, output_rate)),
                rate,
            )
        } else {
            let demo = Demo {
                voice: make_voice(output_rate),
                output_rate,
                cursor: 0,
                remainder: 0,
            };
            (None, OutputSource::Demo(Box::new(demo)), DEMO_RATE)
        };
        let rates = (input_rate, output_rate);
        let output = with_device_format!(
            dest.sample_format(),
            output_stream,
            &output_device,
            dest.into(),
            source,
            Arc::clone(&meters),
            tx
        )
        .map_err(|e| format!("Open destination: {e}"))?;
        if let Some(mic) = &input {
            mic.play().map_err(|e| format!("Start microphone: {e}"))?;
        }
        output
            .play()
            .map_err(|e| format!("Start destination: {e}"))?;
        Ok(Self {
            _input: input,
            _output: output,
            meters,
            rates,
            events,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_rate_capture_renders_held_notes_then_mutes_on_release() {
        use crate::midi::Performance;
        let p = Arc::new(Preset::robot());
        let keys = Arc::new(Performance::default());
        let meters = Arc::new(Meters::default());
        let (tx, rx) = RingBuffer::new(8192);
        let mut cap = Capture {
            voice: Voice {
                performance: Arc::clone(&keys),
                last: 0.0,
                transition: 0.0,
                anchor: 0.0,
                controls: Arc::new(RwLock::new(Arc::clone(&p))),
                vocoder: Vocoder::at_rate(p.bands, 44100.0),
                current: p,
                rate: 44100.0,
            },
            samples: tx,
            meters: Arc::clone(&meters),
            channel_count: 2,
        };
        let mut play = Playback::new(rx, 44100, 48000);
        let mut stereo = [0.0_f32; 960];
        let mut phase = 0.0_f32;
        keys.screen_note(69, true);
        let mut rows = Vec::new();
        for packet in 0..55 {
            if packet == 35 {
                keys.screen_note(69, false);
            }
            let mut data = [0.0_f32; 882];
            for frame in data.as_chunks_mut::<2>().0 {
                phase = (phase + 217.0 / 44100.0).fract();
                frame[1] = 0.25 * (phase * std::f32::consts::TAU).sin();
            }
            cap.process(&data);
            play.render(&mut stereo, 2, &meters);
            rows.extend(stereo.as_chunks::<2>().0.iter().map(|p| p[0]));
        }
        let note = &rows[4800..14400];
        let crossings = note
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count();
        assert!(
            (75..=104).contains(&crossings),
            "A4 should produce about 88 cycles, got {crossings}"
        );
        assert!(
            note.iter().any(|s| s.abs() > 0.02),
            "right input channel must reach output"
        );
        assert!(
            rows[24000..].iter().all(|s| s.abs() < 1e-5),
            "released performance must be silent"
        );
        assert_eq!(meters.dropouts(), 0);
    }

    #[test]
    fn stereo_playback_preserves_tone_duration_across_rates() {
        const RATE: u32 = 48_000;
        for output_rate in [44_100, 48_000, 96_000] {
            let (mut tx, rx) = RingBuffer::new(4096);
            let mut bridge = Playback::new(rx, RATE, output_rate);
            let meters = Meters::default();
            let mut crossings = 0;
            let mut prev = 0.0;
            for block in 0..100u32 {
                for i in 0..480u32 {
                    // Exactly 100 periods per second.
                    let sample = if (block * 480 + i) % 480 < 240 {
                        0.5
                    } else {
                        -0.5
                    };
                    tx.push(sample)
                        .expect("rate conversion must keep the queue bounded");
                }
                let mut stereo = vec![0.0_f32; frames_for_ms(output_rate, 10) * 2];
                bridge.render(&mut stereo, 2, &meters);
                for pair in stereo.as_chunks::<2>().0 {
                    assert_eq!(pair[0].to_bits(), pair[1].to_bits());
                    if pair[0] > 0.0 && prev <= 0.0 {
                        crossings += 1;
                    }
                    prev = pair[0];
                }
            }
            assert!(
                (98..=101).contains(&crossings),
                "{output_rate} Hz produced {crossings} cycles"
            );
            assert_eq!(meters.dropouts(), 0);
        }
    }

    #[test]
    fn empty_route_emits_digital_silence() {
        let (_tx, rx) = RingBuffer::new(2048);
        let mut bridge = Playback::new(rx, 44_100, 48_000);
        let mut samples = [u16::MAX; 16];
        bridge.render(&mut samples, 2, &Meters::default());
        assert_eq!(samples, [u16::EQUILIBRIUM; 16]);
    }
}
