//! MIDI assignments: knobs to voice controls, pads and program changes to voices.
use crate::design::caption;
use crate::midi::Event;
use egui::Ui;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use voxforge_dsp::{Param, Preset};

const MAX_CC: f32 = 127.0;
const PICKUP_WINDOW: f32 = 2.0 / MAX_CC;
const FILE: &str = "midi-controls.json";
const FIRST_KNOB: u8 = 70;
const MOD_WHEEL: u8 = 1;
/// The eight knobs of a compact controller, in panel order, plus the wheel.
const DEFAULT_KNOBS: [Param; 8] = [
    Param::Pitch,
    Param::Formant,
    Param::Growl,
    Param::Breath,
    Param::Drive,
    Param::Echo,
    Param::Reverb,
    Param::OutputGain,
];
/// Controls saved by the first release, in their file order.
const LEGACY_SLOTS: [Param; 8] = [
    Param::Formant,
    Param::Brightness,
    Param::Drive,
    Param::Chorus,
    Param::Vibrato,
    Param::Breath,
    Param::Compression,
    Param::OutputGain,
];

/// What a pad or a program change selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Pad(u8),
    Program(u8),
}

impl Trigger {
    fn label(self) -> String {
        match self {
            Self::Pad(note) => format!("Pad note {note}"),
            Self::Program(number) => format!("Program {}", u16::from(number) + 1),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// Control identifier to controller number.
    controls: BTreeMap<String, u8>,
    /// Voice triggers and the voice each one selects.
    voices: Vec<(Trigger, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Learning {
    Control(Param),
    Voice,
}

#[derive(Clone, Copy, Default)]
struct Pickup {
    previous: Option<f32>,
    caught: bool,
}

pub struct Mapping {
    controls: Vec<(Param, u8)>,
    voices: Vec<(Trigger, String)>,
    pickup: [Pickup; Param::ALL.len()],
    learning: Option<Learning>,
    path: Option<PathBuf>,
    pub status: String,
}

fn default_controls() -> Vec<(Param, u8)> {
    DEFAULT_KNOBS
        .into_iter()
        .zip(FIRST_KNOB..)
        .chain(std::iter::once((Param::Vibrato, MOD_WHEEL)))
        .collect()
}

fn position(param: Param) -> usize {
    Param::ALL
        .iter()
        .position(|p| *p == param)
        .expect("every control is listed")
}

fn valid_cc(number: u8) -> bool {
    // Sustain and the channel-mode messages are handled as performance input.
    number < 120 && number != 64
}

impl Mapping {
    pub fn load(dir: Option<PathBuf>) -> Self {
        let path = dir.map(|dir| dir.join(FILE));
        let mut mapping = Self {
            controls: default_controls(),
            voices: Vec::new(),
            pickup: [Pickup::default(); Param::ALL.len()],
            learning: None,
            path,
            status: String::new(),
        };
        if let Some(path) = mapping.path.as_deref() {
            match std::fs::read_to_string(path) {
                Ok(text) => match Self::decode(&text) {
                    Ok((controls, voices)) => {
                        mapping.controls = controls;
                        mapping.voices = voices;
                    }
                    Err(e) => {
                        mapping.status =
                            format!("MIDI assignments were reset because the file is damaged: {e}");
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => mapping.status = format!("Cannot read MIDI assignments: {e}"),
            }
        }
        mapping
    }

    #[allow(clippy::type_complexity)] // The two assignment lists, named at the call site.
    fn decode(json: &str) -> Result<(Vec<(Param, u8)>, Vec<(Trigger, String)>), String> {
        // The first release stored eight optional controller numbers.
        if let Ok(legacy) = serde_json::from_str::<[Option<u8>; 8]>(json) {
            let controls: Vec<(Param, u8)> = LEGACY_SLOTS
                .into_iter()
                .zip(legacy)
                .filter_map(|(param, cc)| cc.map(|cc| (param, cc)))
                .collect();
            Self::check(&controls)?;
            return Ok((controls, Vec::new()));
        }
        let saved: Saved = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let controls = saved
            .controls
            .iter()
            .map(|(id, &cc)| {
                Param::from_id(id)
                    .map(|param| (param, cc))
                    .ok_or_else(|| format!("unknown control {id}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::check(&controls)?;
        for (i, (trigger, _)) in saved.voices.iter().enumerate() {
            let number = match *trigger {
                Trigger::Pad(n) | Trigger::Program(n) => n,
            };
            if number > 127 || saved.voices[..i].iter().any(|(other, _)| other == trigger) {
                return Err(format!("invalid or repeated {}", trigger.label()));
            }
        }
        Ok((controls, saved.voices))
    }

    fn check(controls: &[(Param, u8)]) -> Result<(), String> {
        for (i, &(_, cc)) in controls.iter().enumerate() {
            if !valid_cc(cc) || controls[..i].iter().any(|&(_, other)| other == cc) {
                return Err(format!("invalid or repeated CC {cc}"));
            }
        }
        Ok(())
    }

    fn save(&self) -> Result<(), String> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        let saved = Saved {
            controls: self
                .controls
                .iter()
                .map(|&(param, cc)| (param.spec().id.to_owned(), cc))
                .collect(),
            voices: self.voices.clone(),
        };
        let data = serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?;
        crate::store::write_atomic(path, &data).map_err(|e| e.to_string())
    }

    fn stored(&mut self, done: String) {
        self.status = match self.save() {
            Ok(()) => done,
            Err(e) => format!("{done} It applies to this session only: {e}"),
        };
    }

    /// Make every knob wait until it passes the current value again.
    pub fn rearm(&mut self) {
        for pickup in &mut self.pickup {
            pickup.caught = false;
        }
    }

    fn knob(&mut self, cc: u8, value: u8, voice: &mut Preset) -> bool {
        if let Some(Learning::Control(param)) = self.learning {
            if !valid_cc(cc) {
                self.status = format!("CC {cc} is reserved. Turn a different knob.");
                return false;
            }
            self.learning = None;
            self.controls
                .retain(|&(other, number)| other != param && number != cc);
            self.controls.push((param, cc));
            self.pickup[position(param)] = Pickup::default();
            self.stored(format!("{} now follows CC {cc}.", param.spec().label));
            return false;
        }
        let Some(&(param, _)) = self.controls.iter().find(|&&(_, number)| number == cc) else {
            return false;
        };
        // Soft pickup: a knob takes over only once it reaches the value on
        // screen, so switching voices never makes a level jump.
        let physical = f32::from(value) / MAX_CC;
        let target = param.normalized(voice);
        let pickup = &mut self.pickup[position(param)];
        let previous = pickup.previous.replace(physical);
        pickup.caught |= (physical - target).abs() <= PICKUP_WINDOW
            || previous.is_some_and(|prev| (target - prev) * (target - physical) <= 0.0);
        if pickup.caught {
            param.set_normalized(voice, physical);
        }
        pickup.caught
    }

    fn trigger(&mut self, trigger: Trigger, current: &Preset) -> Option<String> {
        if self.learning == Some(Learning::Voice) {
            self.learning = None;
            self.voices.retain(|(other, _)| *other != trigger);
            self.voices.push((trigger, current.name.clone()));
            self.voices.sort();
            self.stored(format!(
                "{} now selects {}.",
                trigger.label(),
                current.display_title()
            ));
            return None;
        }
        self.voices
            .iter()
            .find(|(other, _)| *other == trigger)
            .map(|(_, name)| name.clone())
    }

    /// Apply controller events. Returns whether a control moved, and the
    /// voice a pad or program change asked for.
    pub fn apply(
        &mut self,
        events: &[Event],
        voice: &mut Preset,
        library: &[Preset],
    ) -> (bool, Option<Preset>) {
        let mut changed = false;
        let mut pick = None;
        for &event in events {
            match event {
                Event::Control { number, value } => changed |= self.knob(number, value, voice),
                Event::Pad { note } => {
                    if let Some(name) = self.trigger(Trigger::Pad(note), voice) {
                        pick = self.find(&name, library).or(pick);
                    }
                }
                Event::Program { number } => {
                    // An assigned program wins. Otherwise programs walk the library in order.
                    let assigned = self.has_program(number);
                    let next = match self.trigger(Trigger::Program(number), voice) {
                        Some(name) => self.find(&name, library),
                        None if assigned || self.has_program(number) => None,
                        None => library.get(usize::from(number)).cloned(),
                    };
                    pick = next.or(pick);
                }
            }
        }
        (changed, pick)
    }

    /// The assigned voice, or a note in the status line when it is gone.
    fn find(&mut self, name: &str, library: &[Preset]) -> Option<Preset> {
        let found = library.iter().find(|v| v.name == name).cloned();
        if found.is_none() {
            self.status = format!("The voice “{name}” assigned here no longer exists.");
        }
        found
    }

    /// Drop pad and program assignments that point at a deleted voice.
    pub fn forget(&mut self, name: &str) {
        let before = self.voices.len();
        self.voices.retain(|(_, voice)| voice != name);
        if self.voices.len() != before {
            if let Err(e) = self.save() {
                self.status = format!("Cannot save MIDI assignments: {e}");
            }
        }
    }

    fn has_program(&self, program: u8) -> bool {
        self.voices
            .iter()
            .any(|(trigger, _)| *trigger == Trigger::Program(program))
    }

    pub fn show(&mut self, ui: &mut Ui, voice: &Preset) {
        ui.label(
            "Choose Learn, then turn a knob. A knob takes over once it passes the value on screen.",
        );
        for param in Param::ALL {
            if !param.applies(voice.engine) {
                continue;
            }
            let spec = param.spec();
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(spec.label);
                let assigned = self
                    .controls
                    .iter()
                    .find(|&&(other, _)| other == param)
                    .map(|&(_, cc)| cc);
                ui.monospace(assigned.map_or_else(|| "—".into(), |cc| format!("CC {cc}")));
                let listening = self.learning == Some(Learning::Control(param));
                if ui
                    .button(if listening { "Cancel" } else { "Learn" })
                    .labelled_by(label.id)
                    .on_hover_text(format!("Learn a knob for {}", spec.label))
                    .clicked()
                {
                    self.learning = (!listening).then_some(Learning::Control(param));
                    self.status = if listening {
                        String::new()
                    } else {
                        format!("Turn a knob for {}.", spec.label)
                    };
                }
                if assigned.is_some()
                    && ui
                        .button("Clear")
                        .labelled_by(label.id)
                        .on_hover_text(format!("Remove the knob from {}", spec.label))
                        .clicked()
                {
                    self.controls.retain(|&(other, _)| other != param);
                    self.stored(format!("{} is no longer assigned.", spec.label));
                }
            });
        }
        ui.separator();
        ui.label(
            "Pads on MIDI channel 10 and program changes can select voices. Unassigned program changes step through the library in order.",
        );
        let listening = self.learning == Some(Learning::Voice);
        let title = voice.display_title();
        if ui
            .button(if listening {
                String::from("Cancel")
            } else {
                format!("Assign a pad to {title}")
            })
            .clicked()
        {
            self.learning = (!listening).then_some(Learning::Voice);
            self.status = if listening {
                String::new()
            } else {
                format!("Strike a pad or send a program change for {title}.")
            };
        }
        let mut remove = None;
        for (trigger, name) in &self.voices {
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(format!("{} → {name}", trigger.label()));
                if ui.button("Remove").labelled_by(label.id).clicked() {
                    remove = Some(*trigger);
                }
            });
        }
        if let Some(trigger) = remove {
            self.voices.retain(|(other, _)| *other != trigger);
            self.stored(format!("{} is no longer assigned.", trigger.label()));
        }
        if !self.status.is_empty() {
            let status = caption(ui, &self.status);
            ui.ctx().accesskit_node_builder(status.id, |node| {
                node.set_live(egui::accesskit::Live::Polite);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapping() -> Mapping {
        Mapping::load(None)
    }

    fn knob(number: u8, value: u8) -> Event {
        Event::Control { number, value }
    }

    #[test]
    fn pickup_prevents_level_jumps_on_voice_change() {
        let mut m = mapping();
        let mut p = Preset::neutral();
        // Output gain sits on the eighth default knob.
        assert!(!m.knob(77, 0, &mut p));
        assert_eq!(p.output_gain.to_bits(), 1.0_f32.to_bits());
        assert!(m.knob(77, 64, &mut p));
        assert!(m.knob(77, 127, &mut p));
        assert_eq!(p.output_gain.to_bits(), 2.0_f32.to_bits());
        p.output_gain = 0.3;
        m.rearm();
        assert!(!m.knob(77, 120, &mut p));
        assert!(m.knob(77, 10, &mut p));
    }

    #[test]
    fn learning_moves_a_knob_and_frees_its_old_control() {
        let mut m = mapping();
        let mut p = Preset::neutral();
        m.learning = Some(Learning::Control(Param::Reverb));
        let (changed, pick) = m.apply(&[knob(70, 5)], &mut p, &[]);
        assert!(!changed && pick.is_none());
        assert!(m.controls.contains(&(Param::Reverb, 70)));
        assert!(
            m.controls.iter().all(|&(param, _)| param != Param::Pitch),
            "CC 70 no longer drives pitch"
        );
        assert_eq!(m.controls.iter().filter(|&&(_, cc)| cc == 70).count(), 1);
        m.learning = Some(Learning::Control(Param::Pitch));
        m.apply(&[knob(64, 5)], &mut p, &[]);
        assert!(m.learning.is_some(), "sustain cannot be learned as a knob");
    }

    #[test]
    fn pads_and_programs_select_voices() {
        let library = Preset::all();
        let mut m = mapping();
        let mut current = Preset::by_name("cowboy").expect("factory voice");
        // Unassigned pads do nothing. Unassigned programs walk the library.
        let (_, pick) = m.apply(&[Event::Pad { note: 36 }], &mut current, library);
        assert!(pick.is_none());
        let (_, pick) = m.apply(&[Event::Program { number: 2 }], &mut current, library);
        assert_eq!(pick.expect("third voice").name, library[2].name);
        let (_, pick) = m.apply(
            &[Event::Program { number: 127 }],
            &mut current,
            &library[..4],
        );
        assert!(pick.is_none(), "a program past the end selects nothing");
        // Learn the pad for the current voice, then use it from another voice.
        m.learning = Some(Learning::Voice);
        let (_, pick) = m.apply(&[Event::Pad { note: 36 }], &mut current, library);
        assert!(pick.is_none() && m.learning.is_none());
        let mut other = Preset::by_name("robot").expect("factory voice");
        let (_, pick) = m.apply(&[Event::Pad { note: 36 }], &mut other, library);
        assert_eq!(pick.expect("assigned voice").name, "cowboy");
        // An assigned program overrides the library order.
        m.learning = Some(Learning::Voice);
        m.apply(&[Event::Program { number: 2 }], &mut other, library);
        let (_, pick) = m.apply(&[Event::Program { number: 2 }], &mut current, library);
        assert_eq!(pick.expect("assigned program").name, "robot");
    }

    #[test]
    fn a_deleted_voice_is_reported_and_its_assignments_can_be_forgotten() {
        let library = Preset::all();
        let mut m = mapping();
        let mut current = Preset::by_name("cowboy").expect("factory voice");
        m.voices = vec![
            (Trigger::Pad(36), String::from("robot")),
            (Trigger::Pad(37), String::from("gone-voice")),
            (Trigger::Program(4), String::from("gone-voice")),
        ];
        // A stale program in the same batch must not cancel a valid pad.
        let events = [Event::Pad { note: 36 }, Event::Program { number: 4 }];
        let (_, pick) = m.apply(&events, &mut current, library);
        assert_eq!(pick.expect("the valid pad still selects").name, "robot");
        assert!(m.status.contains("gone-voice"), "{}", m.status);
        let (_, pick) = m.apply(&[Event::Pad { note: 37 }], &mut current, library);
        assert!(pick.is_none());
        m.forget("gone-voice");
        assert_eq!(m.voices, [(Trigger::Pad(36), String::from("robot"))]);
    }

    #[test]
    fn saved_files_round_trip_and_first_release_files_migrate() {
        let dir = std::env::temp_dir().join(format!("voxforge-map-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut m = Mapping::load(Some(dir.clone()));
        let mut voice = Preset::by_name("batman").expect("factory voice");
        m.learning = Some(Learning::Control(Param::Room));
        m.apply(&[knob(20, 1)], &mut voice, &[]);
        m.learning = Some(Learning::Voice);
        m.apply(&[Event::Pad { note: 40 }], &mut voice, &[]);
        let reloaded = Mapping::load(Some(dir.clone()));
        assert!(reloaded.controls.contains(&(Param::Room, 20)));
        assert_eq!(
            reloaded.voices,
            [(Trigger::Pad(40), String::from("batman"))]
        );
        assert!(reloaded.status.is_empty(), "{}", reloaded.status);
        std::fs::write(dir.join(FILE), "[70,null,72,73,74,75,76,77]").expect("write");
        let legacy = Mapping::load(Some(dir.clone()));
        assert!(legacy.controls.contains(&(Param::Formant, 70)));
        assert!(legacy.controls.contains(&(Param::OutputGain, 77)));
        assert!(legacy.controls.iter().all(|&(p, _)| p != Param::Brightness));
        for damaged in [
            "[70,70,72,73,74,75,76,77]",
            r#"{"controls":{"nope":1},"voices":[]}"#,
            "nonsense",
        ] {
            std::fs::write(dir.join(FILE), damaged).expect("write");
            let reset = Mapping::load(Some(dir.clone()));
            assert!(reset.status.contains("damaged"), "{damaged}");
            assert_eq!(reset.controls, default_controls());
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
