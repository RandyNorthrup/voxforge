//! MIDI input. Notes reach the audio thread through lock-free state. Knobs,
//! pads and program changes reach the studio as events.
use midir::{MidiInput, MidiInputConnection, MidiInputPort};
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicU8, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use voxforge_dsp::PlayedKeys;

const NOTES: usize = 128;
const CHANNELS: usize = 16;
const RESCAN: Duration = Duration::from_secs(2);
const CLIENT: &str = "VoxForge";
/// General MIDI percussion channel, where controller pads send their notes.
pub const PAD_CHANNEL: u8 = 9;
const SCREEN_VELOCITY: u8 = 100;
const NOTE_OFF: u8 = 0x80;
const NOTE_ON: u8 = 0x90;
const CONTROL: u8 = 0xb0;
const PROGRAM: u8 = 0xc0;
const PITCH_BEND: u8 = 0xe0;
const SUSTAIN: u8 = 64;
const ALL_SOUND_OFF: u8 = 120;
const RESET_CONTROLLERS: u8 = 121;
const FIRST_NOTES_OFF: u8 = 123;
const DATA_MAX: u8 = 127;
const BEND_CENTER: i16 = 8192;
/// Words that common keyboard controllers use in their port names.
const KEYBOARD_HINTS: [&str; 5] = ["key", "mpk", "piano", "lab", "oxygen"];

/// Held notes and wheel position, shared with the audio thread.
pub struct Performance {
    midi: [AtomicU8; NOTES],
    screen: [AtomicU8; NOTES],
    /// When set, the voice is silent until a key is held.
    pub gate: AtomicBool,
    bend: AtomicI16,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            midi: std::array::from_fn(|_| AtomicU8::new(0)),
            screen: std::array::from_fn(|_| AtomicU8::new(0)),
            gate: AtomicBool::new(false),
            bend: AtomicI16::new(0),
        }
    }
}

impl Performance {
    pub fn velocity(&self, note: u8) -> u8 {
        let slot = usize::from(note.min(DATA_MAX));
        self.midi[slot]
            .load(Ordering::Relaxed)
            .max(self.screen[slot].load(Ordering::Relaxed))
    }

    pub fn screen_note(&self, note: u8, down: bool) {
        self.screen[usize::from(note.min(DATA_MAX))]
            .store(if down { SCREEN_VELOCITY } else { 0 }, Ordering::Relaxed);
    }

    pub fn clear_screen(&self) {
        for key in &self.screen {
            key.store(0, Ordering::Relaxed);
        }
    }

    fn clear_midi(&self) {
        self.bend.store(0, Ordering::Relaxed);
        for key in &self.midi {
            key.store(0, Ordering::Relaxed);
        }
    }

    /// The lowest held notes, up to the polyphony of the voice processor.
    pub fn keys(&self) -> PlayedKeys {
        let mut keys = PlayedKeys {
            gate: self.gate.load(Ordering::Relaxed),
            bend: self.bend.load(Ordering::Relaxed),
            ..PlayedKeys::default()
        };
        let active = (0..=DATA_MAX)
            .map(|n| (n, self.velocity(n)))
            .filter(|&(_, v)| v > 0);
        for (slot, note) in keys.notes.iter_mut().zip(active) {
            *slot = note;
        }
        keys
    }
}

/// Controller input for the studio to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Control {
        number: u8,
        value: u8,
    },
    /// A pad on the percussion channel was struck.
    Pad {
        note: u8,
    },
    Program {
        number: u8,
    },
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
    events: mpsc::Sender<Event>,
}

impl Receiver {
    fn new(state: Arc<Performance>, events: mpsc::Sender<Event>) -> Self {
        Self {
            channels: std::array::from_fn(|_| Channel::default()),
            state,
            events,
        }
    }

    fn publish(&self, note: usize) {
        let velocity = self
            .channels
            .iter()
            .map(|c| c.velocity[note])
            .max()
            .unwrap_or_default();
        self.state.midi[note].store(velocity, Ordering::Relaxed);
    }

    fn publish_all(&self) {
        for note in 0..NOTES {
            self.publish(note);
        }
    }

    fn send(&self, event: Event) {
        // The studio may have closed its end. Notes keep working regardless.
        let _ = self.events.send(event);
    }

    /// Handle one complete MIDI message. Anything malformed is ignored.
    fn receive(&mut self, message: &[u8]) {
        let Some((&status, data)) = message.split_first() else {
            return;
        };
        if status < NOTE_OFF || data.iter().any(|&byte| byte > DATA_MAX) {
            return;
        }
        let kind = status & 0xf0;
        let channel = status & 0x0f;
        match (kind, data) {
            (PROGRAM, &[number]) => self.send(Event::Program { number }),
            (NOTE_ON, &[note, velocity]) if channel == PAD_CHANNEL => {
                if velocity > 0 {
                    self.send(Event::Pad { note });
                }
            }
            (NOTE_OFF, &[_, _]) if channel == PAD_CHANNEL => {}
            (NOTE_ON, &[note, velocity]) if velocity > 0 => {
                let ch = &mut self.channels[usize::from(channel)];
                ch.down[usize::from(note)] = true;
                ch.velocity[usize::from(note)] = velocity;
                self.publish(usize::from(note));
            }
            (NOTE_OFF | NOTE_ON, &[note, _]) => {
                let ch = &mut self.channels[usize::from(channel)];
                ch.down[usize::from(note)] = false;
                if !ch.sustain {
                    ch.velocity[usize::from(note)] = 0;
                }
                self.publish(usize::from(note));
            }
            (PITCH_BEND, &[low, high]) => {
                self.state.bend.store(
                    (i16::from(high) << 7) + i16::from(low) - BEND_CENTER,
                    Ordering::Relaxed,
                );
            }
            (CONTROL, &[number, value]) => self.control(channel, number, value),
            _ => {}
        }
    }

    fn control(&mut self, channel: u8, number: u8, value: u8) {
        let ch = &mut self.channels[usize::from(channel)];
        match number {
            SUSTAIN => ch.sustain = value >= 64,
            ALL_SOUND_OFF => {
                ch.down.fill(false);
                ch.velocity.fill(0);
            }
            RESET_CONTROLLERS => {
                ch.sustain = false;
                self.state.bend.store(0, Ordering::Relaxed);
            }
            FIRST_NOTES_OFF..=DATA_MAX => ch.down.fill(false),
            // Local control and reserved channel-mode messages.
            122 => return,
            _ => {
                self.send(Event::Control { number, value });
                return;
            }
        }
        if !ch.sustain {
            for (velocity, held) in ch.velocity.iter_mut().zip(ch.down) {
                if !held {
                    *velocity = 0;
                }
            }
        }
        self.publish_all();
    }
}

fn scan() -> Result<Vec<(MidiInputPort, String)>, String> {
    let input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    // A port that cannot report its name is skipped. The others stay usable.
    Ok(input
        .ports()
        .into_iter()
        .filter_map(|port| input.port_name(&port).ok().map(|name| (port, name)))
        .collect())
}

type Ports = Result<Vec<(MidiInputPort, String)>, String>;

pub struct Midi {
    pub state: Arc<Performance>,
    pub ports: Vec<(MidiInputPort, String)>,
    pub selected: Option<MidiInputPort>,
    /// Name of the port the performer chose. It outlives a disconnection,
    /// so the controller is picked up again when it returns.
    pub wanted: Option<String>,
    connection: Option<MidiInputConnection<Receiver>>,
    pub error: Option<String>,
    sender: mpsc::Sender<Event>,
    events: mpsc::Receiver<Event>,
    scans: Option<mpsc::Receiver<Ports>>,
}

impl Default for Midi {
    /// No device access. Used by tests and as the base for [`Midi::new`].
    fn default() -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            state: Arc::new(Performance::default()),
            ports: Vec::new(),
            selected: None,
            wanted: None,
            connection: None,
            error: None,
            sender,
            events,
            scans: None,
        }
    }
}

impl Midi {
    /// Scan once now, then keep scanning on a background thread so a slow
    /// MIDI driver never stalls the window.
    pub fn new(preferred: Option<&str>) -> Self {
        let mut midi = Self::default();
        midi.accept(scan());
        let wanted = preferred.map(str::to_ascii_lowercase);
        let port = midi
            .ports
            .iter()
            .find(|(_, name)| wanted.as_deref() == Some(name.to_ascii_lowercase().as_str()))
            .or_else(|| {
                // Without a remembered choice, pick up a lone port or the
                // first one that names itself as a keyboard.
                if wanted.is_some() {
                    None
                } else if midi.ports.len() == 1 {
                    midi.ports.first()
                } else {
                    midi.ports.iter().find(|(_, name)| {
                        let name = name.to_ascii_lowercase();
                        KEYBOARD_HINTS.iter().any(|hint| name.contains(hint))
                    })
                }
            })
            .map(|(port, _)| port.clone());
        midi.wanted = preferred.map(str::to_owned);
        if let Some(port) = port {
            midi.select(Some(port));
            // Remember an automatic pick too, so it reconnects like a chosen one.
            if midi.wanted.is_none() {
                midi.wanted = midi.selected_name().map(str::to_owned);
            }
        }
        let (tx, scans) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("voxforge-midi-scan".into())
            .spawn(move || loop {
                std::thread::sleep(RESCAN);
                if tx.send(scan()).is_err() {
                    return;
                }
            });
        match spawned {
            Ok(_) => midi.scans = Some(scans),
            Err(e) => midi.error = Some(format!("MIDI device watch unavailable: {e}")),
        }
        midi
    }

    pub fn selected_name(&self) -> Option<&str> {
        self.ports
            .iter()
            .find(|(port, _)| Some(port) == self.selected.as_ref())
            .map(|(_, name)| name.as_str())
    }

    fn disconnect(&mut self) {
        self.connection.take();
        self.state.clear_midi();
    }

    /// Connect to a port the performer picked, or to none, and remember it.
    pub fn choose(&mut self, port: Option<MidiInputPort>) {
        self.wanted = port.as_ref().and_then(|wanted| {
            self.ports
                .iter()
                .find(|(port, _)| port == wanted)
                .map(|(_, name)| name.clone())
        });
        self.select(port);
    }

    fn select(&mut self, port: Option<MidiInputPort>) {
        self.disconnect();
        self.selected.clone_from(&port);
        self.error = None;
        let Some(port) = port else {
            return;
        };
        let receiver = Receiver::new(Arc::clone(&self.state), self.sender.clone());
        let opened = MidiInput::new(CLIENT)
            .map_err(|e| e.to_string())
            .and_then(|input| {
                input
                    .connect(
                        &port,
                        CLIENT,
                        |_, message, receiver| {
                            // This runs on a driver thread. A panic must never
                            // cross into the operating system's MIDI code.
                            let guarded =
                                std::panic::AssertUnwindSafe(|| receiver.receive(message));
                            let _ = std::panic::catch_unwind(guarded);
                        },
                        receiver,
                    )
                    .map_err(|e| e.to_string())
            });
        match opened {
            Ok(connection) => self.connection = Some(connection),
            Err(e) => {
                self.selected = None;
                self.error = Some(format!(
                    "MIDI input unavailable. Close other MIDI apps or choose another port. {e}"
                ));
            }
        }
    }

    fn accept(&mut self, scanned: Ports) {
        match scanned {
            Ok(ports) => {
                self.ports = ports;
                let gone = self
                    .selected
                    .as_ref()
                    .is_some_and(|s| !self.ports.iter().any(|(p, _)| p == s));
                if gone {
                    self.disconnect();
                    self.selected = None;
                    self.error = Some(
                        "MIDI controller disconnected. It reconnects when plugged back in.".into(),
                    );
                }
                if self.selected.is_none() {
                    // The chosen controller is back, or was plugged in late.
                    let back = self
                        .ports
                        .iter()
                        .find(|(_, name)| Some(name) == self.wanted.as_ref())
                        .map(|(port, _)| port.clone());
                    if back.is_some() {
                        self.select(back);
                    }
                }
            }
            // One failed scan says nothing about the open connection. Keep it.
            Err(e) => self.error = Some(format!("MIDI scan: {e}")),
        }
    }

    /// Apply finished background scans and return new controller events.
    pub fn poll(&mut self) -> Vec<Event> {
        let latest = self
            .scans
            .as_ref()
            .and_then(|scans| scans.try_iter().last());
        if let Some(scanned) = latest {
            self.accept(scanned);
        }
        self.events.try_iter().collect()
    }

    /// Scan immediately, for the retry button.
    pub fn refresh(&mut self) {
        self.accept(scan());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receiver() -> (Arc<Performance>, Receiver, mpsc::Receiver<Event>) {
        let state = Arc::new(Performance::default());
        let (tx, rx) = mpsc::channel();
        (Arc::clone(&state), Receiver::new(state, tx), rx)
    }

    #[test]
    fn midi_chords_sustain_and_screen_releases_are_independent() {
        let (state, mut rx, _events) = receiver();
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
    }

    #[test]
    fn playing_a_note_never_turns_on_the_key_gate() {
        let (state, mut rx, _events) = receiver();
        rx.receive(&[0x90, 60, 100]);
        rx.receive(&[0x80, 60, 0]);
        let keys = state.keys();
        assert!(
            !keys.gate,
            "touching a key must not mute the hands-free voice"
        );
        assert!(keys.notes.iter().all(|n| n.1 == 0));
    }

    #[test]
    fn pads_knobs_and_program_changes_reach_the_studio_not_the_pitch() {
        let (state, mut rx, events) = receiver();
        rx.receive(&[0x99, 36, 110]);
        rx.receive(&[0x89, 36, 0]);
        rx.receive(&[0x99, 37, 0]);
        rx.receive(&[0xb0, 71, 64]);
        rx.receive(&[0xc0, 5]);
        rx.receive(&[0xb0, 1, 127]);
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [
                Event::Pad { note: 36 },
                Event::Control {
                    number: 71,
                    value: 64
                },
                Event::Program { number: 5 },
                Event::Control {
                    number: 1,
                    value: 127
                },
            ]
        );
        assert!(
            state.keys().notes.iter().all(|n| n.1 == 0),
            "pads must not hold a pitch"
        );
    }

    #[test]
    fn malformed_and_unrelated_messages_are_ignored() {
        let (state, mut rx, events) = receiver();
        for message in [
            &[][..],
            &[0x90],
            &[0x90, 60],
            &[0x90, 200, 127],
            &[0x90, 60, 200],
            &[0x40, 60, 100],
            &[0xf8],
            &[0xfe],
            &[0xf0, 0x7e, 0x7f, 0x06, 0x01, 0xf7],
            &[0xd0, 90],
            &[0xa0, 60, 90],
            &[0xb0, 122, 0],
            &[0xc0, 200],
            &[0x90, 60, 100, 5],
        ] {
            rx.receive(message);
        }
        assert!(state.keys().notes.iter().all(|n| n.1 == 0));
        assert_eq!(events.try_iter().count(), 0);
    }

    #[test]
    fn every_possible_short_message_is_handled_without_panicking() {
        let (state, mut rx, events) = receiver();
        let mut seed = 0x2F6E_2B1D_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed.to_le_bytes()
        };
        for _ in 0..200_000 {
            let bytes = next();
            let length = usize::from(bytes[3] % 5);
            rx.receive(&bytes[..length.min(4)]);
            let _ = state.keys();
        }
        for status in 0..=u8::MAX {
            for first in [0, 1, 63, 64, 119, 120, 121, 122, 123, 127, 128, 255] {
                rx.receive(&[status, first, 0]);
                rx.receive(&[status, first, 127]);
                rx.receive(&[status, first]);
            }
        }
        drop(events);
        // The studio closing its end must not disturb note handling.
        rx.receive(&[0xb0, 70, 1]);
        rx.receive(&[0x90, 60, 100]);
        assert_eq!(state.velocity(60), 100);
    }

    #[test]
    fn a_failed_scan_keeps_the_remembered_controller() {
        let mut midi = Midi {
            wanted: Some(String::from("MPK mini 3")),
            ..Midi::default()
        };
        midi.accept(Err(String::from("driver busy")));
        assert_eq!(midi.wanted.as_deref(), Some("MPK mini 3"));
        assert!(midi
            .error
            .as_deref()
            .is_some_and(|e| e.contains("driver busy")));
        // A scan that finds no ports leaves the choice in place for later.
        midi.accept(Ok(Vec::new()));
        assert_eq!(midi.wanted.as_deref(), Some("MPK mini 3"));
        assert!(midi.selected.is_none());
    }

    #[test]
    fn more_held_notes_than_voices_keeps_the_lowest() {
        let (state, mut rx, _events) = receiver();
        for note in 40..60 {
            rx.receive(&[0x90, note, 90]);
        }
        let keys = state.keys();
        assert_eq!(keys.notes[0], (40, 90));
        assert_eq!(keys.notes[7], (47, 90));
    }
}
