//! Device discovery and the live session: capture, the shared voice
//! processor, and bounded hand-off to the playback devices and the recorder.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, DeviceId, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;
use voxforge_dsp::{Input, Preset, Vocoder};

const BLOCK: usize = 256;
/// Audio held back before playback starts. It absorbs the timing jitter of
/// two devices that each deliver about ten milliseconds at a time.
const PREFILL_MS: u32 = 30;
const BUFFER_MS: u32 = 300;
const MILLIS: u32 = 1000;
const MAX_CLOCK_CORRECTION: f64 = 0.002;
/// Smoothing of the buffer-fill reading that steers the clock correction.
const FILL_SMOOTHING: f64 = 0.02;
const FADE_SECONDS: f32 = 0.005;
const DEMO_FILL_MS: u32 = 70;
const DEMO_SLEEP: Duration = Duration::from_millis(4);
const TAPE_SECONDS: u32 = 4;
const TAPE_SLEEP: Duration = Duration::from_millis(20);
const RECORDING_BITS: u16 = 16;
/// Devices report a discontinuity while their streams start. Gaps inside
/// this window are part of starting up and are not shown.
const SETTLE: Duration = Duration::from_millis(1500);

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

    /// The playback side of a virtual cable, which other apps record from.
    pub fn virtual_cable(&self) -> Option<&Endpoint> {
        self.outputs.iter().find(|d| is_cable_playback(&d.name))
    }
}

pub fn is_cable_playback(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("cable input")
}

pub fn is_cable_capture(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("cable output")
}

#[derive(Default)]
pub struct Meters {
    input: AtomicU32,
    output: AtomicU32,
    dropouts: AtomicU32,
    reserve_ms: AtomicU32,
}

impl Meters {
    /// Peak levels since the last call.
    pub fn peaks(&self) -> (f32, f32) {
        (
            f32::from_bits(self.input.swap(0, Ordering::Relaxed)),
            f32::from_bits(self.output.swap(0, Ordering::Relaxed)),
        )
    }

    pub fn dropouts(&self) -> u32 {
        self.dropouts.load(Ordering::Relaxed)
    }

    /// Forget the gaps counted so far.
    fn clear_dropouts(&self) {
        self.dropouts.store(0, Ordering::Relaxed);
    }

    /// Audio currently waiting for the main playback device, in milliseconds.
    pub fn reserve_ms(&self) -> u32 {
        self.reserve_ms.load(Ordering::Relaxed)
    }

    fn raise(meter: &AtomicU32, peak: f32) {
        // Non-negative floats order the same way as their bit patterns.
        meter.fetch_max(peak.to_bits(), Ordering::Relaxed);
    }
}

/// Switches the studio flips while audio runs.
pub struct Live {
    pub bypass: AtomicBool,
    gain: AtomicU32,
    gate: AtomicU32,
    /// Set by the recorder while it wants audio.
    recording: AtomicBool,
    /// Tells the recorder to finish its take.
    stop_take: AtomicBool,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            bypass: AtomicBool::new(false),
            gain: AtomicU32::new(1.0_f32.to_bits()),
            gate: AtomicU32::new(0.0_f32.to_bits()),
            recording: AtomicBool::new(false),
            stop_take: AtomicBool::new(false),
        }
    }
}

impl Live {
    pub fn set_input(&self, input: Input) {
        self.gain.store(input.gain.to_bits(), Ordering::Relaxed);
        self.gate.store(input.gate.to_bits(), Ordering::Relaxed);
    }

    fn input(&self) -> Input {
        Input {
            gain: f32::from_bits(self.gain.load(Ordering::Relaxed)),
            gate: f32::from_bits(self.gate.load(Ordering::Relaxed)),
        }
    }
}

// Resample between independent capture and playback clocks. Only the reader
// advances its cursor. The prefill absorbs normal callback jitter.
struct Playback {
    samples: Consumer<f32>,
    prefill: usize,
    input_rate: u32,
    ratio: f64,
    fraction: f64,
    fill: f64,
    pair: Option<(f32, f32)>,
    fade: f32,
    fade_step: f32,
}

impl Playback {
    fn new(samples: Consumer<f32>, input_rate: u32, output_rate: u32) -> Self {
        let prefill = frames_for_ms(input_rate, PREFILL_MS).max(2);
        #[allow(clippy::cast_precision_loss)] // PCM sample rates are below 2^24.
        let fade_step = 1.0 / (FADE_SECONDS * output_rate as f32);
        Self {
            samples,
            prefill,
            input_rate,
            ratio: f64::from(input_rate) / f64::from(output_rate),
            fraction: 0.0,
            fill: f64::from(u32::try_from(prefill).expect("bounded prefill")),
            pair: None,
            fade: 0.0,
            fade_step,
        }
    }

    fn render<T: Sample + FromSample<f32>>(
        &mut self,
        output: &mut [T],
        channels: usize,
        meters: Option<&Meters>,
    ) {
        output.fill(T::EQUILIBRIUM);
        let mut available = self.samples.slots();
        let target = f64::from(u32::try_from(self.prefill).expect("bounded prefill"));
        let starting = self.pair.is_none();
        if starting && available < self.prefill {
            return;
        }
        if starting {
            // Keep only the reserve. Capture usually starts before playback,
            // and anything older than the reserve would only add delay.
            while available > self.prefill {
                if self.samples.pop().is_err() {
                    break;
                }
                available -= 1;
            }
            self.pair = self.samples.pop().ok().zip(self.samples.pop().ok());
            self.fraction = 0.0;
            self.fill = target;
            self.fade = 0.0;
        }
        let now = f64::from(u32::try_from(available).expect("bounded ring capacity"));
        self.fill += FILL_SMOOTHING * (now - self.fill);
        let correction = ((self.fill - target) / target).clamp(-1.0, 1.0) * MAX_CLOCK_CORRECTION;
        let step = self.ratio * (1.0 + correction);
        let mut peak = 0.0_f32;
        for frame in output.chunks_exact_mut(channels) {
            let Some((mut left, mut right)) = self.pair else {
                break;
            };
            #[allow(clippy::cast_possible_truncation)] // Interpolation fraction is in [0,1).
            let sample = (left + (right - left) * self.fraction as f32) * self.fade;
            self.fade = (self.fade + self.fade_step).min(1.0);
            peak = peak.max(sample.abs());
            frame.fill(T::from_sample(sample));
            self.fraction += step;
            while self.fraction >= 1.0 {
                left = right;
                let Ok(next) = self.samples.pop() else {
                    self.pair = None;
                    if let Some(meters) = meters {
                        meters.dropouts.fetch_add(1, Ordering::Relaxed);
                    }
                    break;
                };
                right = next;
                self.fraction -= 1.0;
            }
            if self.pair.is_some() {
                self.pair = Some((left, right));
            }
        }
        if let Some(meters) = meters {
            Meters::raise(&meters.output, peak);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // The fill is a non-negative frame count far below 2^32.
            let reserve = (self.fill * f64::from(MILLIS) / f64::from(self.input_rate)) as u32;
            meters.reserve_ms.store(reserve, Ordering::Relaxed);
        }
    }
}

fn frames_for_ms(rate: u32, ms: u32) -> usize {
    usize::try_from(u64::from(rate) * u64::from(ms) / u64::from(MILLIS))
        .expect("audio buffer fits address space")
}

pub type Controls = Arc<RwLock<Arc<Preset>>>;

/// The voice processor with its live inputs, owned by the audio thread.
struct Voice {
    performance: Arc<crate::midi::Performance>,
    live: Arc<Live>,
    last: f32,
    transition: f32,
    anchor: f32,
    current: Arc<Preset>,
    controls: Controls,
    vocoder: Vocoder,
    rate: f32,
}

impl Voice {
    fn new(
        rate: u32,
        controls: &Controls,
        performance: &Arc<crate::midi::Performance>,
        live: &Arc<Live>,
    ) -> Result<Self, String> {
        let current = Arc::clone(&*controls.read().map_err(|_| "Voice controls unavailable")?);
        if !voxforge_dsp::RATES.contains(&rate) {
            return Err(format!(
                "This device runs at {rate} Hz. VoxForge supports {} to {} Hz.",
                voxforge_dsp::RATES.start(),
                voxforge_dsp::RATES.end()
            ));
        }
        #[allow(clippy::cast_precision_loss)] // PCM sample rates are below 2^24.
        let rate = rate as f32;
        Ok(Self {
            performance: Arc::clone(performance),
            live: Arc::clone(live),
            last: 0.0,
            transition: 0.0,
            anchor: 0.0,
            vocoder: Vocoder::new(rate),
            current,
            controls: Arc::clone(controls),
            rate,
        })
    }

    fn process(&mut self, mono: &[f32], wet: &mut [f32]) {
        if let Ok(next) = self.controls.try_read() {
            // A different voice starts from clean state behind a short
            // crossfade. Turning a control keeps the audio running.
            if next.name != self.current.name || next.engine != self.current.engine {
                self.vocoder.reset();
                self.anchor = self.last;
                self.transition = 1.0;
            }
            self.current = Arc::clone(&next);
        }
        if self.live.bypass.load(Ordering::Relaxed) {
            wet.copy_from_slice(mono);
        } else {
            self.vocoder.set_input(self.live.input());
            self.vocoder.set_keys(self.performance.keys());
            self.vocoder
                .process_block(mono, wet, &self.current, self.rate);
        }
        let fade_step = 1.0 / (FADE_SECONDS * self.rate);
        for out in wet {
            if self.transition > 0.0 {
                *out += self.transition * (self.anchor - *out);
                self.transition = (self.transition - fade_step).max(0.0);
            }
            self.last = *out;
        }
    }
}

/// Where processed audio goes: the main device, the monitor and the recorder.
struct Sinks {
    main: Producer<f32>,
    monitor: Option<Producer<f32>>,
    tape: Producer<f32>,
    live: Arc<Live>,
    meters: Arc<Meters>,
}

impl Sinks {
    fn push(&mut self, wet: &[f32]) {
        let mut overrun = false;
        let recording = self.live.recording.load(Ordering::Relaxed);
        for &sample in wet {
            overrun |= self.main.push(sample).is_err();
            if let Some(monitor) = &mut self.monitor {
                // The monitor is a convenience copy. It may drop samples
                // without disturbing the main route.
                let _ = monitor.push(sample);
            }
            if recording {
                overrun |= self.tape.push(sample).is_err();
            }
        }
        if overrun {
            self.meters.dropouts.fetch_add(1, Ordering::Relaxed);
        }
    }
}

struct Capture {
    voice: Voice,
    sinks: Sinks,
    channel_count: u16,
}

impl Capture {
    fn process<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        let channels = usize::from(self.channel_count);
        let mut peak = 0.0_f32;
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
            self.sinks.push(&wet[..count]);
        }
        Meters::raise(&self.sinks.meters.input, peak);
    }
}

const DEMO: &[u8] = include_bytes!("../../../assets/demo-24k.pcm");
const DEMO_RATE: u32 = 24_000;

/// Plays the built-in spoken phrase through the voice in place of a microphone.
struct Demo {
    voice: Voice,
    sinks: Sinks,
    cursor: usize,
    remainder: u32,
    rate: u32,
    capacity: usize,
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
        let mix = self.remainder as f32 / self.rate as f32;
        let left = at(self.cursor);
        let sample = left + mix * (at(self.cursor + 1) - left);
        self.remainder += DEMO_RATE;
        self.cursor = (self.cursor
            + usize::try_from(self.remainder / self.rate).expect("PCM step fits usize"))
            % frames;
        self.remainder %= self.rate;
        sample
    }

    /// Produce one block when the playback buffer has room for it.
    fn fill(&mut self) -> bool {
        let queued = self.capacity - self.sinks.main.slots();
        if queued >= frames_for_ms(self.rate, DEMO_FILL_MS) {
            return false;
        }
        let mut dry = [0.0; BLOCK];
        let mut wet = [0.0; BLOCK];
        let mut peak = 0.0_f32;
        for x in &mut dry {
            *x = self.next();
            peak = peak.max(x.abs());
        }
        self.voice.process(&dry, &mut wet);
        self.sinks.push(&wet);
        Meters::raise(&self.sinks.meters.input, peak);
        true
    }
}

/// What a running session reports to the studio.
pub enum Event {
    /// The session cannot continue.
    Fatal(String),
    /// Something changed that the performer should know about.
    Notice(String),
}

/// The thread that feeds the demo voice. Dropping it stops the thread.
struct DemoThread {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for DemoThread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct Session {
    input: Option<Stream>,
    output: Option<Stream>,
    monitor: Option<Stream>,
    demo: Option<DemoThread>,
    pub meters: Arc<Meters>,
    /// Processing rate and main playback rate.
    pub rates: (u32, u32),
    pub events: mpsc::Receiver<Event>,
    live: Arc<Live>,
    tape: Arc<Mutex<Option<Consumer<f32>>>>,
    started: std::time::Instant,
    settled: bool,
}

fn error_handler(
    side: &'static str,
    meters: Arc<Meters>,
    events: mpsc::Sender<Event>,
) -> impl FnMut(cpal::Error) + Send {
    move |error| match error.kind() {
        // A late buffer is counted and shown as a number, never as a failure.
        cpal::ErrorKind::Xrun => {
            meters.dropouts.fetch_add(1, Ordering::Relaxed);
        }
        cpal::ErrorKind::RealtimeDenied => {}
        cpal::ErrorKind::DeviceChanged => {
            let _ = events.send(Event::Notice(format!(
                "{side} settings changed in Windows."
            )));
        }
        _ => {
            let _ = events.send(Event::Fatal(format!("{side}: {error}")));
        }
    }
}

fn input_stream<T: SizedSample>(
    device: &Device,
    config: StreamConfig,
    mut capture: Capture,
    events: mpsc::Sender<Event>,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let meters = Arc::clone(&capture.sinks.meters);
    device.build_input_stream(
        config,
        move |data: &[T], _| capture.process(data),
        error_handler("Microphone", meters, events),
        None,
    )
}

fn output_stream<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut playback: Playback,
    side: &'static str,
    meters: Arc<Meters>,
    metered: bool,
    events: mpsc::Sender<Event>,
) -> Result<Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let shown = Arc::clone(&meters);
    device.build_output_stream(
        config,
        move |data: &mut [T], _| playback.render(data, channels, metered.then_some(&*shown)),
        error_handler(side, meters, events),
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

/// One playback device and the buffer that feeds it.
struct Link {
    reader: Consumer<f32>,
    /// Rate of the audio in the buffer.
    rate: u32,
    side: &'static str,
    /// Whether this device drives the output meter.
    metered: bool,
}

fn playback_stream(
    device: &Device,
    link: Link,
    meters: &Arc<Meters>,
    events: &mpsc::Sender<Event>,
) -> Result<Stream, String> {
    let side = link.side;
    let config = device
        .default_output_config()
        .map_err(|e| format!("{side} settings: {e}"))?;
    let playback = Playback::new(link.reader, link.rate, config.sample_rate());
    with_device_format!(
        config.sample_format(),
        output_stream,
        device,
        config.into(),
        playback,
        side,
        Arc::clone(meters),
        link.metered,
        events.clone()
    )
    .map_err(|e| format!("Open {}: {e}", side.to_lowercase()))
}

fn capture_stream(
    device: &Device,
    config: cpal::SupportedStreamConfig,
    capture: Capture,
    events: mpsc::Sender<Event>,
) -> Result<Stream, String> {
    let stream = with_device_format!(
        config.sample_format(),
        input_stream,
        device,
        config.into(),
        capture,
        events
    )
    .map_err(|e| format!("Open microphone: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("Start microphone: {e}"))?;
    Ok(stream)
}

fn spawn_demo(mut demo: Demo) -> Result<DemoThread, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("voxforge-demo".into())
        .spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                if !demo.fill() {
                    std::thread::sleep(DEMO_SLEEP);
                }
            }
        })
        .map_err(|e| format!("Start demo voice: {e}"))?;
    Ok(DemoThread {
        stop,
        thread: Some(thread),
    })
}

/// The devices and shared state a session runs on.
pub struct Route<'a> {
    /// `None` plays the built-in demo phrase.
    pub input: Option<&'a Endpoint>,
    pub output: &'a Endpoint,
    /// A second playback device that also carries the voice.
    pub monitor: Option<&'a Endpoint>,
    pub controls: &'a Controls,
    pub performance: &'a Arc<crate::midi::Performance>,
    pub live: &'a Arc<Live>,
}

impl Session {
    pub fn start(route: &Route) -> Result<Self, String> {
        let host = cpal::default_host();
        let find = |endpoint: &Endpoint| {
            host.device_by_id(&endpoint.id)
                .ok_or_else(|| format!("{} disconnected. Refresh devices.", endpoint.name))
        };
        let output_device = find(route.output)?;
        let microphone = route
            .input
            .map(|endpoint| {
                let device = find(endpoint)?;
                let config = device
                    .default_input_config()
                    .map_err(|e| format!("Microphone settings: {e}"))?;
                Ok::<_, String>((device, config))
            })
            .transpose()?;
        let output_rate = output_device
            .default_output_config()
            .map_err(|e| format!("Destination settings: {e}"))?
            .sample_rate();
        // The voice runs at the microphone rate, or at the playback rate for the demo.
        let rate = microphone
            .as_ref()
            .map_or(output_rate, |(_, config)| config.sample_rate());
        let meters = Arc::new(Meters::default());
        let (tx, events) = mpsc::channel();
        let capacity = frames_for_ms(rate, BUFFER_MS).max(BLOCK * 4);
        let (main, main_reader) = RingBuffer::new(capacity);
        let (tape, tape_reader) = RingBuffer::new(
            usize::try_from(rate * TAPE_SECONDS).expect("recorder buffer fits address space"),
        );
        let monitor = route
            .monitor
            .filter(|endpoint| endpoint.id != route.output.id)
            .map(|endpoint| {
                let (writer, reader) = RingBuffer::new(capacity);
                let link = Link {
                    reader,
                    rate,
                    side: "Monitor",
                    metered: false,
                };
                playback_stream(&find(endpoint)?, link, &meters, &tx).map(|stream| (writer, stream))
            })
            .transpose()?;
        let (monitor_writer, monitor_stream) = monitor.unzip();
        let voice = Voice::new(rate, route.controls, route.performance, route.live)?;
        let sinks = Sinks {
            main,
            monitor: monitor_writer,
            tape,
            live: Arc::clone(route.live),
            meters: Arc::clone(&meters),
        };
        let link = Link {
            reader: main_reader,
            rate,
            side: "Destination",
            metered: true,
        };
        let output = playback_stream(&output_device, link, &meters, &tx)?;
        let (input, demo) = if let Some((device, mic)) = microphone {
            let capture = Capture {
                voice,
                sinks,
                channel_count: mic.channels(),
            };
            (Some(capture_stream(&device, mic, capture, tx)?), None)
        } else {
            let demo = Demo {
                voice,
                sinks,
                cursor: 0,
                remainder: 0,
                rate,
                capacity,
            };
            (None, Some(spawn_demo(demo)?))
        };
        output
            .play()
            .map_err(|e| format!("Start destination: {e}"))?;
        if let Some(stream) = &monitor_stream {
            stream.play().map_err(|e| format!("Start monitor: {e}"))?;
        }
        Ok(Self {
            input,
            output: Some(output),
            monitor: monitor_stream,
            demo,
            meters,
            rates: (rate, output_rate),
            events,
            live: Arc::clone(route.live),
            tape: Arc::new(Mutex::new(Some(tape_reader))),
            started: std::time::Instant::now(),
            settled: false,
        })
    }

    /// Audio gaps since the streams settled.
    pub fn gaps(&mut self) -> u32 {
        if !self.settled {
            if self.started.elapsed() < SETTLE {
                return 0;
            }
            self.meters.clear_dropouts();
            self.settled = true;
        }
        self.meters.dropouts()
    }

    /// Start writing the processed voice to a WAV file.
    pub fn record(&self, path: &Path) -> Result<Recording, String> {
        let busy = self
            .tape
            .lock()
            .map_err(|_| "Recorder unavailable. Restart the session.")?
            .is_none();
        if busy {
            return Err("A recording is already running.".into());
        }
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: self.rates.0,
            bits_per_sample: RECORDING_BITS,
            sample_format: hound::SampleFormat::Int,
        };
        let writer = hound::WavWriter::create(path, spec)
            .map_err(|e| format!("Create {}: {e}", path.display()))?;
        let live = Arc::clone(&self.live);
        let slot = Arc::clone(&self.tape);
        let target = path.to_path_buf();
        live.stop_take.store(false, Ordering::Relaxed);
        // The thread takes the reader itself. If the thread cannot start,
        // the reader stays in place for the next attempt.
        let thread = std::thread::Builder::new()
            .name("voxforge-recorder".into())
            .spawn(move || {
                let Some(mut reader) = slot.lock().ok().and_then(|mut slot| slot.take()) else {
                    return Err(String::from("Recorder unavailable. Restart the session."));
                };
                // Clear anything left from an earlier take, then start taping.
                while reader.pop().is_ok() {}
                live.recording.store(true, Ordering::Relaxed);
                let result = write_take(writer, &mut reader, &live);
                live.recording.store(false, Ordering::Relaxed);
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(reader);
                }
                result
            })
            .map_err(|e| {
                // Nothing was recorded. Do not leave an empty file behind.
                let _ = std::fs::remove_file(path);
                format!("Start recorder: {e}")
            })?;
        Ok(Recording {
            path: target,
            live: Arc::clone(&self.live),
            thread: Some(thread),
        })
    }
}

fn write_take(
    mut writer: hound::WavWriter<std::io::BufWriter<std::fs::File>>,
    reader: &mut Consumer<f32>,
    live: &Live,
) -> Result<u32, String> {
    let mut frames = 0_u32;
    loop {
        // Read the stop request first, then drain, so audio pushed before
        // the request is always written.
        let running = !live.stop_take.load(Ordering::Relaxed);
        while let Ok(sample) = reader.pop() {
            #[allow(clippy::cast_possible_truncation)] // Clamped to 16-bit full scale.
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
            writer
                .write_sample(value)
                .map_err(|e| format!("Write recording: {e}"))?;
            frames = frames.saturating_add(1);
        }
        if !running {
            break;
        }
        std::thread::sleep(TAPE_SLEEP);
    }
    writer
        .finalize()
        .map_err(|e| format!("Finish recording: {e}"))?;
    Ok(frames)
}

impl Drop for Session {
    fn drop(&mut self) {
        // Stop every producer first, so the recorder sees the complete take
        // when it is told to finish.
        self.input = None;
        self.demo = None;
        self.live.stop_take.store(true, Ordering::Relaxed);
        self.output = None;
        self.monitor = None;
    }
}

/// A take being written to disk.
pub struct Recording {
    pub path: PathBuf,
    live: Arc<Live>,
    thread: Option<JoinHandle<Result<u32, String>>>,
}

impl Recording {
    /// Whether the recorder stopped on its own, for example when the session ended.
    pub fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Stop and close the file. Returns the number of frames written.
    pub fn finish(mut self) -> Result<u32, String> {
        self.live.stop_take.store(true, Ordering::Relaxed);
        self.thread
            .take()
            .ok_or("Recording already finished.")?
            .join()
            .map_err(|_| String::from("The recorder stopped unexpectedly."))?
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.live.stop_take.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::Performance;

    fn voice(name: &str, rate: u32, keys: &Arc<Performance>, live: &Arc<Live>) -> Voice {
        let preset = Arc::new(Preset::by_name(name).expect("factory voice"));
        Voice::new(rate, &Arc::new(RwLock::new(preset)), keys, live).expect("voice")
    }

    fn sinks(meters: &Arc<Meters>, live: &Arc<Live>) -> (Sinks, Consumer<f32>, Consumer<f32>) {
        let (main, main_reader) = RingBuffer::new(16_384);
        let (tape, tape_reader) = RingBuffer::new(65_536);
        (
            Sinks {
                main,
                monitor: None,
                tape,
                live: Arc::clone(live),
                meters: Arc::clone(meters),
            },
            main_reader,
            tape_reader,
        )
    }

    #[test]
    fn mixed_rate_capture_plays_held_notes_and_returns_to_the_performer_on_release() {
        let keys = Arc::new(Performance::default());
        let live = Arc::new(Live::default());
        let meters = Arc::new(Meters::default());
        let (sinks, reader, _tape) = sinks(&meters, &live);
        let mut cap = Capture {
            voice: voice("robot", 44_100, &keys, &live),
            sinks,
            channel_count: 2,
        };
        let mut play = Playback::new(reader, 44_100, 48_000);
        let mut stereo = [0.0_f32; 960];
        let mut phase = 0.0_f32;
        keys.screen_note(69, true);
        let mut rows = Vec::new();
        for packet in 0..80 {
            if packet == 40 {
                keys.screen_note(69, false);
            }
            let mut data = [0.0_f32; 882];
            for frame in data.as_chunks_mut::<2>().0 {
                phase = (phase + 217.0 / 44_100.0).fract();
                frame[1] = 0.25 * (phase * std::f32::consts::TAU).sin();
            }
            cap.process(&data);
            play.render(&mut stereo, 2, Some(&meters));
            rows.extend(stereo.as_chunks::<2>().0.iter().map(|p| p[0]));
        }
        let cycles = |range: std::ops::Range<usize>| {
            rows[range]
                .windows(2)
                .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
                .count()
        };
        let held = cycles(7200..16_800);
        assert!(
            (80..=96).contains(&held),
            "A4 should produce about 88 cycles in 200 ms, got {held}"
        );
        assert!(
            rows[7200..16_800].iter().any(|s| s.abs() > 0.02),
            "right input channel must reach output"
        );
        let released = cycles(28_800..38_400);
        assert!(
            (17..=28).contains(&released),
            "released keys return to the 110 Hz robot pitch, got {released} cycles"
        );
        assert_eq!(meters.dropouts(), 0);
    }

    #[test]
    fn an_unsupported_device_rate_is_an_error_not_a_crash() {
        let keys = Arc::new(Performance::default());
        let live = Arc::new(Live::default());
        let preset = Arc::new(Preset::by_name("clean").expect("factory voice"));
        let controls: Controls = Arc::new(RwLock::new(preset));
        for rate in [0, 4000, 1_000_000] {
            let error = Voice::new(rate, &controls, &keys, &live)
                .err()
                .unwrap_or_else(|| panic!("{rate} Hz must be refused"));
            assert!(error.contains("supports"), "{error}");
        }
        assert!(Voice::new(8000, &controls, &keys, &live).is_ok());
    }

    #[test]
    fn the_key_gate_mutes_the_voice_between_notes() {
        let keys = Arc::new(Performance::default());
        keys.gate.store(true, Ordering::Relaxed);
        let live = Arc::new(Live::default());
        let mut voice = voice("robot", 48_000, &keys, &live);
        let dry = [0.25_f32; BLOCK];
        let mut wet = [0.0_f32; BLOCK];
        for _ in 0..40 {
            voice.process(&dry, &mut wet);
        }
        assert!(
            wet.iter().all(|s| s.abs() < 1e-5),
            "no keys held must be silent"
        );
    }

    #[test]
    fn bypass_passes_the_microphone_through_untouched() {
        let keys = Arc::new(Performance::default());
        let live = Arc::new(Live::default());
        let mut voice = voice("monster", 48_000, &keys, &live);
        let dry: Vec<f32> = (0..BLOCK)
            .map(|i| f32::from(u16::try_from(i).expect("small")) / 600.0)
            .collect();
        let mut wet = vec![0.0; BLOCK];
        // Let the voice-change crossfade finish first.
        for _ in 0..4 {
            voice.process(&dry, &mut wet);
        }
        live.bypass.store(true, Ordering::Relaxed);
        voice.process(&dry, &mut wet);
        assert!(dry
            .iter()
            .zip(&wet)
            .all(|(a, b)| a.to_bits() == b.to_bits()));
    }

    #[test]
    fn turning_a_control_does_not_interrupt_the_audio() {
        let keys = Arc::new(Performance::default());
        let live = Arc::new(Live::default());
        let preset = Preset::by_name("clean").expect("factory voice");
        let controls: Controls = Arc::new(RwLock::new(Arc::new(preset.clone())));
        let mut voice = Voice::new(48_000, &controls, &keys, &live).expect("voice");
        // The same voice with nobody touching it, for comparison.
        let steady: Controls = Arc::new(RwLock::new(Arc::new(preset.clone())));
        let mut reference = Voice::new(48_000, &steady, &keys, &live).expect("voice");
        let mut phase = 0.0_f32;
        let mut worst = 0.0_f32;
        for block in 0..60_u8 {
            // A knob moving on every block, as a MIDI controller would.
            let mut turned = preset.clone();
            turned.output_gain = 0.9 + 0.001 * f32::from(block);
            let gain = turned.output_gain / preset.output_gain;
            *controls.write().expect("controls") = Arc::new(turned);
            let mut dry = [0.0_f32; BLOCK];
            for x in &mut dry {
                phase = (phase + 200.0 / 48_000.0).fract();
                *x = 0.4 * (phase * std::f32::consts::TAU).sin();
            }
            let mut wet = [0.0_f32; BLOCK];
            let mut expected = [0.0_f32; BLOCK];
            voice.process(&dry, &mut wet);
            reference.process(&dry, &mut expected);
            if block > 4 {
                for (heard, wanted) in wet.iter().zip(expected) {
                    worst = worst.max((heard - wanted * gain).abs());
                }
            }
        }
        // Only the gain may differ. A restarted voice or a crossfade from a
        // held sample on each change would pull the waveform far off.
        assert!(
            worst < 0.002,
            "control changes disturbed the audio by {worst}"
        );
    }

    #[test]
    fn stereo_playback_preserves_tone_duration_across_rates() {
        const RATE: u32 = 48_000;
        for output_rate in [44_100, 48_000, 96_000] {
            let (mut tx, rx) = RingBuffer::new(8192);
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
                bridge.render(&mut stereo, 2, Some(&meters));
                for pair in stereo.as_chunks::<2>().0 {
                    assert_eq!(pair[0].to_bits(), pair[1].to_bits());
                    if pair[0] > 0.0 && prev <= 0.0 {
                        crossings += 1;
                    }
                    prev = pair[0];
                }
            }
            assert!(
                (94..=101).contains(&crossings),
                "{output_rate} Hz produced {crossings} cycles"
            );
            assert_eq!(meters.dropouts(), 0);
        }
    }

    #[test]
    fn playback_starts_with_only_its_reserve_however_much_was_captured_first() {
        let (mut tx, rx) = RingBuffer::new(frames_for_ms(48_000, BUFFER_MS));
        let mut bridge = Playback::new(rx, 48_000, 48_000);
        let meters = Meters::default();
        // Capture ran for 200 ms before the playback device asked for audio.
        for i in 0..9600_u16 {
            tx.push(f32::from(i) / 9600.0).expect("room");
        }
        let mut stereo = [0.0_f32; 960];
        bridge.render(&mut stereo, 2, Some(&meters));
        let reserve = frames_for_ms(48_000, PREFILL_MS);
        // The first frame heard is the one a reserve before the newest.
        // It fades in, so read it from the queue position instead.
        assert!(
            bridge.samples.slots() <= reserve,
            "{} frames were kept, the reserve is {reserve}",
            bridge.samples.slots()
        );
        assert!(stereo[958] > 0.84, "the oldest capture must be skipped");
        assert!(meters.reserve_ms() <= PREFILL_MS);
        assert_eq!(meters.dropouts(), 0);
    }

    #[test]
    fn empty_route_emits_digital_silence() {
        let (_tx, rx) = RingBuffer::new(2048);
        let mut bridge = Playback::new(rx, 44_100, 48_000);
        let mut samples = [u16::MAX; 16];
        bridge.render(&mut samples, 2, None);
        assert_eq!(samples, [u16::EQUILIBRIUM; 16]);
    }

    #[test]
    fn playback_survives_irregular_delivery_without_dropouts() {
        // Capture arrives in uneven bursts while playback asks steadily.
        let (mut tx, rx) = RingBuffer::new(frames_for_ms(48_000, BUFFER_MS));
        let mut bridge = Playback::new(rx, 48_000, 48_000);
        let meters = Meters::default();
        let mut owed = 0_usize;
        let mut heard = 0_usize;
        for tick in 0..400_usize {
            owed += 480;
            // Deliver nothing on some ticks and catch up on the next.
            if tick % 5 != 3 {
                for _ in 0..owed {
                    tx.push(0.25).expect("buffer absorbs a late burst");
                }
                owed = 0;
            }
            let mut stereo = [0.0_f32; 960];
            bridge.render(&mut stereo, 2, Some(&meters));
            if tick > 20 {
                heard += stereo.iter().filter(|s| s.abs() > 0.2).count();
            }
        }
        assert_eq!(
            meters.dropouts(),
            0,
            "a 10 ms hiccup must not interrupt audio"
        );
        assert!(heard > 379 * 960 * 99 / 100, "audio was interrupted");
    }

    #[test]
    fn the_demo_voice_feeds_playback_and_the_recorder() {
        let keys = Arc::new(Performance::default());
        let live = Arc::new(Live::default());
        let meters = Arc::new(Meters::default());
        let (sinks, mut reader, mut tape) = sinks(&meters, &live);
        let mut demo = Demo {
            voice: voice("deeper-voice", 48_000, &keys, &live),
            sinks,
            cursor: 0,
            remainder: 0,
            rate: 48_000,
            capacity: 16_384,
        };
        let mut produced = 0;
        while demo.fill() {
            produced += BLOCK;
        }
        assert!(
            produced >= frames_for_ms(48_000, DEMO_FILL_MS) && produced < 16_384,
            "the demo must stop at its target fill, produced {produced}"
        );
        assert!(
            tape.pop().is_err(),
            "nothing is taped until recording starts"
        );
        live.recording.store(true, Ordering::Relaxed);
        let mut loud = false;
        for _ in 0..200 {
            while reader.pop().is_ok() {}
            demo.fill();
        }
        while let Ok(sample) = tape.pop() {
            loud |= sample.abs() > 0.02;
        }
        assert!(loud, "the recorder must receive the processed demo voice");
        assert!(
            meters.peaks().0 > 0.02,
            "the input meter must show the demo"
        );
    }

    #[test]
    fn a_take_is_written_as_a_playable_wav() {
        let live = Arc::new(Live::default());
        let (mut tx, mut rx) = RingBuffer::new(4096);
        for i in 0..2400_u16 {
            tx.push(f32::from(i % 100) / 200.0).expect("room");
        }
        let path = std::env::temp_dir().join(format!("voxforge-take-{}.wav", std::process::id()));
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: RECORDING_BITS,
            sample_format: hound::SampleFormat::Int,
        };
        let writer = hound::WavWriter::create(&path, spec).expect("create take");
        // With the stop already requested, the writer drains and closes.
        live.stop_take.store(true, Ordering::Relaxed);
        let frames = write_take(writer, &mut rx, &live).expect("write take");
        assert_eq!(frames, 2400);
        let reader = hound::WavReader::open(&path).expect("open take");
        assert_eq!(reader.duration(), 2400);
        assert_eq!(reader.spec(), spec);
        let _ = std::fs::remove_file(&path);
    }
}
