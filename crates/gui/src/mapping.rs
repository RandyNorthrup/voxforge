use crate::midi::Performance;
use egui::Ui;
use std::path::{Path, PathBuf};
use voxforge_dsp::Preset;

const COUNT: usize = 8;
const DEFAULT_MAP: [Option<u8>; COUNT] = [
    Some(70),
    Some(71),
    Some(72),
    Some(73),
    Some(74),
    Some(75),
    Some(76),
    Some(77),
];
const LABELS: [&str; COUNT] = [
    "Formant",
    "Brightness",
    "Drive",
    "Chorus",
    "Vibrato",
    "Breath",
    "Compression",
    "Output gain",
];
const MAX_CC: f32 = 127.0;
const PICKUP_WINDOW: f32 = 2.0 / MAX_CC;

fn parameter(p: &mut Preset, i: usize) -> (&mut f32, f32, f32) {
    match i {
        0 => (&mut p.formant, 0.5, 2.0),
        1 => (&mut p.band_bias, -2.0, 2.0),
        2 => (&mut p.distortion, 0.0, 1.0),
        3 => (&mut p.chorus, 0.0, 1.0),
        4 => (&mut p.vibrato, 0.0, 1.0),
        5 => (&mut p.breath, 0.0, 1.0),
        6 => (&mut p.compression, 0.0, 1.0),
        7 => (&mut p.output_gain, 0.0, 2.0),
        _ => unreachable!("eight mapped parameters"),
    }
}

pub struct Mapping {
    cc: [Option<u8>; COUNT],
    previous: [Option<f32>; COUNT],
    picked: [bool; COUNT],
    learning: Option<usize>,
    path: Option<PathBuf>,
    status: String,
}

impl Mapping {
    pub fn load() -> Self {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("VoxForge").join("midi-controls.json"));
        let mut m = Self {
            cc: DEFAULT_MAP,
            previous: [None; COUNT],
            picked: [false; COUNT],
            learning: None,
            path,
            status: String::new(),
        };
        if let Some(path) = m.path.as_deref() {
            match std::fs::read_to_string(path) {
                Ok(s) => match Self::decode(&s) {
                    Ok(cc) => m.cc = cc,
                    Err(e) => {
                        m.cc = [None; COUNT];
                        m.status = format!("Invalid MIDI assignments: {e}. Use Learn to remap.");
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    m.cc = [None; COUNT];
                    m.status = format!("Cannot read MIDI assignments: {e}");
                }
            }
        }
        m
    }

    fn decode(json: &str) -> Result<[Option<u8>; COUNT], String> {
        let cc: [Option<u8>; COUNT] = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for (i, &value) in cc.iter().enumerate() {
            if let Some(v) = value {
                if v >= 120 || v == 64 || cc[..i].contains(&value) {
                    return Err(format!("invalid or repeated CC {v}"));
                }
            }
        }
        Ok(cc)
    }

    fn save(&self) -> Result<(), String> {
        let path = self
            .path
            .as_deref()
            .ok_or("Windows local application data folder unavailable")?;
        let parent = path.parent().ok_or("invalid MIDI settings path")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let data = serde_json::to_vec_pretty(&self.cc).map_err(|e| e.to_string())?;
        write_settings(path, &data).map_err(|e| e.to_string())
    }

    pub fn rearm(&mut self) {
        self.picked.fill(false);
    }

    fn move_knob(&mut self, cc: u8, value: u8, p: &mut Preset) -> bool {
        if let Some(slot) = self.learning.take() {
            if let Some(old) = self.cc.iter().position(|&n| n == Some(cc)) {
                self.cc[old] = None;
            }
            self.cc[slot] = Some(cc);
            self.previous[slot] = None;
            self.picked[slot] = false;
            self.status = match self.save() {
                Ok(()) => format!("{} assigned to CC {cc}.", LABELS[slot]),
                Err(e) => format!("Assignment active for this session. Save failed: {e}"),
            };
            return false;
        }
        let Some(slot) = self.cc.iter().position(|&n| n == Some(cc)) else {
            return false;
        };
        let physical = f32::from(value) / MAX_CC;
        let (field, min, max) = parameter(p, slot);
        let target = (*field - min) / (max - min);
        let previous = self.previous[slot].replace(physical);
        self.picked[slot] |= (physical - target).abs() <= PICKUP_WINDOW
            || previous.is_some_and(|prev| (target - prev) * (target - physical) <= 0.0);
        if self.picked[slot] {
            *field = min + physical * (max - min);
        }
        self.picked[slot]
    }

    pub fn apply(&mut self, state: &Performance, preset: &mut Preset) -> bool {
        let mut changed = false;
        for cc in 0..120 {
            if let Some(value) = state.take_cc(cc) {
                changed |= self.move_knob(cc, value, preset);
            }
        }
        changed
    }

    pub fn show(&mut self, ui: &mut Ui, preset: &mut Preset) {
        egui::CollapsingHeader::new("MIDI knob assignments").show(ui, |ui| {
            ui.label(
                "Choose Learn, then turn a controller knob. Cross the current value to pick it up.",
            );
            for (slot, label) in LABELS.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    let (value, _, _) = parameter(preset, slot);
                    let label_id = ui.label(format!("{label}  {value:.2}")).id;
                    ui.monospace(
                        self.cc[slot].map_or_else(|| "Unassigned".into(), |n| format!("CC {n}")),
                    );
                    let listening = self.learning == Some(slot);
                    if ui
                        .button(if listening { "Cancel" } else { "Learn" })
                        .labelled_by(label_id)
                        .on_hover_text(format!("Learn {label}"))
                        .clicked()
                    {
                        self.learning = if listening { None } else { Some(slot) };
                        self.status = if listening {
                            String::new()
                        } else {
                            format!("Turn a knob for {label}.")
                        };
                    }
                });
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
        });
    }
}

pub fn write_settings(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, data)?;
    let result = std::fs::rename(&temp, path);
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pickup_prevents_level_jumps_on_preset_change() {
        let mut m = Mapping {
            cc: DEFAULT_MAP,
            previous: [None; COUNT],
            picked: [false; COUNT],
            learning: None,
            path: None,
            status: String::new(),
        };
        let mut p = Preset::neutral();
        assert!(!m.move_knob(77, 0, &mut p));
        assert_eq!(p.output_gain.to_bits(), 1.0_f32.to_bits());
        assert!(m.move_knob(77, 64, &mut p));
        assert!(m.move_knob(77, 127, &mut p));
        assert_eq!(p.output_gain.to_bits(), 2.0_f32.to_bits());
        p.output_gain = 0.3;
        m.rearm();
        assert!(!m.move_knob(77, 120, &mut p));
        assert!(m.move_knob(77, 10, &mut p));
        assert!(Mapping::decode("[70,70,72,73,74,75,76,77]").is_err());
    }
}
