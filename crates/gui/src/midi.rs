use midir::{MidiInput, MidiInputConnection, MidiInputPort};
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use voxforge_dsp::dsp::PlayedKeys;

const NOTES: usize = 128;
const CHANNELS: usize = 16;
const RESCAN: Duration = Duration::from_secs(2);
const CLIENT: &str = "VoxForge carrier input";

pub struct Performance {
    midi: [AtomicU8; NOTES],
    screen: [AtomicU8; NOTES],
    pub keyed: AtomicBool,
    cc: [AtomicU8; 120],
    bend: AtomicI16,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            midi: std::array::from_fn(|_| AtomicU8::new(0)),
            screen: std::array::from_fn(|_| AtomicU8::new(0)),
            keyed: AtomicBool::new(false),
            cc: std::array::from_fn(|_| AtomicU8::new(u8::MAX)),
            bend: AtomicI16::new(0),
        }
    }
}

impl Performance {
    pub fn velocity(&self, n: u8) -> u8 {
        self.midi[usize::from(n)]
            .load(Ordering::Relaxed)
            .max(self.screen[usize::from(n)].load(Ordering::Relaxed))
    }

    pub fn screen_note(&self, n: u8, down: bool) {
        self.screen[usize::from(n)].store(if down { 100 } else { 0 }, Ordering::Relaxed);
        if down {
            self.keyed.store(true, Ordering::Relaxed);
        }
    }

    pub fn clear_screen(&self) {
        for key in &self.screen {
            key.store(0, Ordering::Relaxed);
        }
    }

    pub fn take_cc(&self, cc: u8) -> Option<u8> {
        let v = self.cc[usize::from(cc)].swap(u8::MAX, Ordering::Relaxed);
        (v != u8::MAX).then_some(v)
    }

    pub fn keys(&self) -> PlayedKeys {
        let mut keys = PlayedKeys {
            keyboard: self.keyed.load(Ordering::Relaxed),
            bend: self.bend.load(Ordering::Relaxed),
            ..PlayedKeys::default()
        };
        if keys.keyboard {
            let active = (0..=127u8)
                .map(|n| (n, self.velocity(n)))
                .filter(|&(_, v)| v > 0);
            for (slot, note) in keys.notes.iter_mut().zip(active) {
                *slot = note;
            }
        }
        keys
    }
}

struct Channel {
    down: [bool; NOTES],
    velocity: [u8; NOTES],
    sustain: bool,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            down: [false; NOTES],
            velocity: [0; NOTES],
            sustain: false,
        }
    }
}

struct Receiver {
    channels: [Channel; CHANNELS],
    state: Arc<Performance>,
}

impl Receiver {
    fn new(state: Arc<Performance>) -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            state,
        }
    }

    fn publish(&self, n: usize) {
        let v = self
            .channels
            .iter()
            .map(|c| c.velocity[n])
            .max()
            .expect("16 MIDI channels");
        self.state.midi[n].store(v, Ordering::Relaxed);
    }

    fn receive(&mut self, message: &[u8]) {
        let &[status, key, value] = message else {
            return;
        };
        if key > 127 || value > 127 {
            return;
        }
        let n = usize::from(key);
        let ch = &mut self.channels[usize::from(status & 0x0f)];
        match status & 0xf0 {
            0x90 if value > 0 => {
                ch.down[n] = true;
                ch.velocity[n] = value;
                self.state.keyed.store(true, Ordering::Relaxed);
                self.publish(n);
            }
            0x80 | 0x90 => {
                ch.down[n] = false;
                if !ch.sustain {
                    ch.velocity[n] = 0;
                }
                self.publish(n);
            }
            0xe0 => {
                self.state.bend.store(
                    (i16::from(value) << 7) + i16::from(key) - 8192,
                    Ordering::Relaxed,
                );
            }
            0xb0 if key < 120 && key != 64 => {
                self.state.cc[n].store(value, Ordering::Relaxed);
            }
            0xb0 => {
                match key {
                    64 => ch.sustain = value >= 64,
                    120 => {
                        ch.down.fill(false);
                        ch.velocity.fill(0);
                    }
                    121 => {
                        ch.sustain = false;
                        self.state.bend.store(0, Ordering::Relaxed);
                    }
                    123..=127 => ch.down.fill(false),
                    _ => return,
                }
                if !ch.sustain {
                    for (v, held) in ch.velocity.iter_mut().zip(ch.down) {
                        if !held {
                            *v = 0;
                        }
                    }
                }
                for note in 0..NOTES {
                    self.publish(note);
                }
            }
            _ => {}
        }
    }
}

pub struct Midi {
    pub state: Arc<Performance>,
    pub ports: Vec<(MidiInputPort, String)>,
    pub selected: Option<MidiInputPort>,
    connection: Option<MidiInputConnection<Receiver>>,
    pub error: Option<String>,
    last_scan: Instant,
}

impl Default for Midi {
    fn default() -> Self {
        Self {
            state: Arc::new(Performance::default()),
            ports: Vec::new(),
            selected: None,
            connection: None,
            error: None,
            last_scan: Instant::now(),
        }
    }
}

impl Midi {
    pub fn new() -> Self {
        let mut midi = Self::default();
        midi.refresh();
        let mpk = midi
            .ports
            .iter()
            .find(|(_, name)| name.to_ascii_lowercase().contains("mpk mini"))
            .map(|(port, _)| port.clone());
        if let Some(port) = mpk {
            midi.select(Some(port));
        }
        midi
    }

    fn disconnect(&mut self) {
        self.connection.take();
        self.state.bend.store(0, Ordering::Relaxed);
        for n in &self.state.midi {
            n.store(0, Ordering::Relaxed);
        }
    }

    pub fn select(&mut self, port: Option<MidiInputPort>) {
        self.disconnect();
        self.selected.clone_from(&port);
        self.error = None;
        if let Some(port) = port {
            let open = || {
                let input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
                input
                    .connect(
                        &port,
                        CLIENT,
                        |_, msg, rx| rx.receive(msg),
                        Receiver::new(Arc::clone(&self.state)),
                    )
                    .map_err(|e| e.to_string())
            };
            match open() {
                Ok(connection) => self.connection = Some(connection),
                Err(e) => {
                    self.error = Some(format!(
                    "MIDI input unavailable. Close other MIDI clients or choose another port. {e}"
                ));
                }
            }
        }
    }

    pub fn poll(&mut self) {
        if self.last_scan.elapsed() >= RESCAN {
            self.refresh();
        }
    }

    pub fn refresh(&mut self) {
        self.last_scan = Instant::now();
        let scan = || {
            let input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
            input
                .ports()
                .into_iter()
                .map(|p| {
                    input
                        .port_name(&p)
                        .map(|name| (p, name))
                        .map_err(|e| e.to_string())
                })
                .collect::<Result<Vec<_>, _>>()
        };
        match scan() {
            Ok(ports) => {
                self.ports = ports;
                if self
                    .selected
                    .as_ref()
                    .is_some_and(|s| !self.ports.iter().any(|(p, _)| p == s))
                {
                    self.disconnect();
                    self.selected = None;
                    self.error = Some(
                        "MIDI controller disconnected. Reconnect it and select its input.".into(),
                    );
                }
            }
            Err(e) => {
                self.disconnect();
                self.selected = None;
                self.error = Some(format!("MIDI scan: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn midi_chords_sustain_and_screen_releases_are_independent() {
        let state = Arc::new(Performance::default());
        let mut rx = Receiver::new(Arc::clone(&state));
        rx.receive(&[0x90, 60, 91]);
        rx.receive(&[0x91, 64, 100]);
        rx.receive(&[0xb0, 64, 127]);
        rx.receive(&[0x90, 60, 0]);
        assert_eq!(&state.keys().notes[..2], &[(60, 91), (64, 100)]);
        state.screen_note(60, true);
        rx.receive(&[0xb0, 64, 0]);
        assert_eq!(state.velocity(60), 100);
        state.clear_screen();
        assert_eq!(state.velocity(60), 0);
        rx.receive(&[0x81, 64, 0]);
        assert_eq!(state.velocity(64), 0);
        rx.receive(&[0x91, 80, 50]);
        rx.receive(&[0x90, 80, 70]);
        rx.receive(&[0xb0, 120, 0]);
        assert_eq!(state.velocity(80), 50);
        rx.receive(&[0xb1, 123, 0]);
        assert_eq!(state.velocity(80), 0);
        rx.receive(&[0xe0, 127, 127]);
        assert_eq!(state.keys().bend, 8191);
        rx.receive(&[0xe0, 0, 64]);
        assert_eq!(state.keys().bend, 0);
        rx.receive(&[0x90, 200, 127]);
        rx.receive(&[0x90]);
        assert!(state.keys().notes.iter().all(|n| n.1 == 0));
    }
}
