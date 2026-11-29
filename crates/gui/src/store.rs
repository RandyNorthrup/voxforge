//! Files the studio keeps between sessions: settings and the user's voices.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use voxforge_dsp::preset::Category;
use voxforge_dsp::{validate, Preset};

const APP_FOLDER: &str = "VoxForge";
const SETTINGS_FILE: &str = "settings.json";
const VOICES_FOLDER: &str = "voices";
const RECORDINGS_PARENT: &str = "Music";

/// `%LOCALAPPDATA%\VoxForge`, where settings and saved voices live.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join(APP_FOLDER))
}

/// `%USERPROFILE%\Music\VoxForge`, where recordings are written.
pub fn recordings_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(|home| PathBuf::from(home).join(RECORDINGS_PARENT).join(APP_FOLDER))
}

/// Replace a file in one step so an interrupted save cannot corrupt it.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, data)?;
    let result = std::fs::rename(&temp, path);
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Choices restored at the next launch. Devices are remembered by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub input: Option<String>,
    pub demo: bool,
    pub output: Option<String>,
    pub monitor: Option<String>,
    pub voice: Option<String>,
    pub input_gain_db: f32,
    /// Noise gate threshold in dBFS. `None` leaves the gate off.
    pub gate_db: Option<f32>,
    pub midi: Option<String>,
    pub key_gate: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            input: None,
            demo: false,
            output: None,
            monitor: None,
            voice: None,
            input_gain_db: 0.0,
            gate_db: None,
            midi: None,
            key_gate: false,
        }
    }
}

pub const GAIN_RANGE_DB: std::ops::RangeInclusive<f32> = -24.0..=24.0;
pub const GATE_RANGE_DB: std::ops::RangeInclusive<f32> = -80.0..=-10.0;
pub const DEFAULT_GATE_DB: f32 = -50.0;

impl Settings {
    /// Read settings, reporting a problem instead of silently resetting.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Cannot read settings: {e}")),
        };
        let mut settings: Self =
            serde_json::from_str(&text).map_err(|e| format!("Settings file is damaged: {e}"))?;
        if !settings.input_gain_db.is_finite() {
            settings.input_gain_db = 0.0;
        }
        settings.input_gain_db = settings
            .input_gain_db
            .clamp(*GAIN_RANGE_DB.start(), *GAIN_RANGE_DB.end());
        settings.gate_db = settings
            .gate_db
            .filter(|db| db.is_finite())
            .map(|db| db.clamp(*GATE_RANGE_DB.start(), *GATE_RANGE_DB.end()));
        Ok(settings)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(path, &data).map_err(|e| format!("Cannot save settings: {e}"))
    }
}

/// The folder of voices the user saved, plus where settings are kept.
pub struct Store {
    dir: Option<PathBuf>,
    pub voices: Vec<Preset>,
}

impl Store {
    /// A store that keeps everything in memory. Used by tests.
    pub fn in_memory() -> Self {
        Self {
            dir: None,
            voices: Vec::new(),
        }
    }

    /// Open the store in a folder. Returns it with any files that failed to load.
    pub fn open(dir: PathBuf) -> (Self, Vec<String>) {
        let mut store = Self {
            dir: Some(dir),
            voices: Vec::new(),
        };
        let problems = store.reload();
        (store, problems)
    }

    pub fn settings_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(SETTINGS_FILE))
    }

    /// The folder everything is kept in, when the store is on disk.
    pub fn dir(&self) -> Option<PathBuf> {
        self.dir.clone()
    }

    fn voices_dir(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(VOICES_FOLDER))
    }

    fn reload(&mut self) -> Vec<String> {
        self.voices.clear();
        let mut problems = Vec::new();
        let Some(folder) = self.voices_dir() else {
            return problems;
        };
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return problems,
            Err(e) => return vec![format!("Cannot read saved voices: {e}")],
        };
        for path in entries.filter_map(|entry| entry.ok().map(|e| e.path())) {
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            match read_voice(&path) {
                Ok(voice) => self.voices.push(voice),
                Err(e) => problems.push(format!(
                    "Skipped {}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }
        }
        self.voices.sort_by_key(Preset::display_title);
        problems
    }

    /// Save a voice under the user's library. A factory name is not allowed.
    pub fn save(&mut self, voice: &Preset) -> Result<(), String> {
        validate(voice).map_err(|e| e.to_string())?;
        if Preset::by_name(&voice.name).is_some() {
            return Err(format!(
                "“{}” is a built-in voice. Save your version under another name.",
                voice.display_title()
            ));
        }
        let mut saved = voice.clone();
        saved.category = Category::Custom;
        if let Some(folder) = self.voices_dir() {
            let data = serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?;
            write_atomic(&folder.join(format!("{}.json", saved.name)), &data)
                .map_err(|e| format!("Cannot save voice: {e}"))?;
        }
        self.voices.retain(|v| v.name != saved.name);
        self.voices.push(saved);
        self.voices.sort_by_key(Preset::display_title);
        Ok(())
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        if !self.voices.iter().any(|v| v.name == name) {
            return Err(String::from("Only voices you saved can be deleted."));
        }
        if let Some(folder) = self.voices_dir() {
            match std::fs::remove_file(folder.join(format!("{name}.json"))) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot delete voice: {e}")),
            }
        }
        self.voices.retain(|v| v.name != name);
        Ok(())
    }
}

/// Load and validate one voice file. Voices from files join the user library.
pub fn read_voice(path: &Path) -> Result<Preset, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read file: {e}"))?;
    let mut voice: Preset =
        serde_json::from_str(&text).map_err(|e| format!("not a voice file: {e}"))?;
    validate(&voice).map_err(|e| e.to_string())?;
    voice.category = Category::Custom;
    Ok(voice)
}

/// Turn a display name into a voice identifier: lowercase words joined by hyphens.
pub fn identifier(title: &str) -> String {
    let mut id = String::new();
    for c in title.trim().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("voxforge-store-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn saved_voices_reload_and_delete_from_their_own_folder() {
        let dir = folder("voices");
        let (mut store, problems) = Store::open(dir.clone());
        assert!(problems.is_empty() && store.voices.is_empty());
        let mut voice = Preset::by_name("batman").expect("factory voice");
        voice.name = identifier("  My Gravel Voice! ");
        voice.title = String::from("My Gravel Voice");
        voice.growl = 0.9;
        store.save(&voice).expect("save");
        assert_eq!(voice.name, "my-gravel-voice");
        let (reopened, problems) = Store::open(dir.clone());
        assert_eq!(problems, [] as [String; 0]);
        assert_eq!(reopened.voices.len(), 1);
        assert_eq!(reopened.voices[0].growl.to_bits(), 0.9_f32.to_bits());
        assert_eq!(reopened.voices[0].category, Category::Custom);
        store.delete("my-gravel-voice").expect("delete");
        assert_eq!(Store::open(dir.clone()).0.voices, []);
        assert!(
            store.delete("batman").is_err(),
            "factory voices cannot be deleted"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn factory_names_and_invalid_voices_are_refused() {
        let mut store = Store::in_memory();
        let factory = Preset::by_name("robot").expect("factory voice");
        assert!(store
            .save(&factory)
            .expect_err("factory name")
            .contains("built-in"));
        let mut broken = factory;
        broken.name = String::from("mine");
        broken.pitch = 99.0;
        assert!(store.save(&broken).expect_err("range").contains("pitch"));
        assert_eq!(store.voices, []);
    }

    #[test]
    fn damaged_files_are_reported_and_good_ones_still_load() {
        let dir = folder("damaged");
        let voices = dir.join(VOICES_FOLDER);
        std::fs::create_dir_all(&voices).expect("folder");
        std::fs::write(voices.join("broken.json"), "{ not json").expect("write");
        std::fs::write(
            voices.join("loud.json"),
            r#"{"name":"loud","output_gain":9}"#,
        )
        .expect("write");
        std::fs::write(
            voices.join("fine.json"),
            r#"{"name":"fine","engine":"morph","pitch":2}"#,
        )
        .expect("write");
        std::fs::write(voices.join("notes.txt"), "ignored").expect("write");
        let (store, problems) = Store::open(dir.clone());
        assert_eq!(store.voices.len(), 1);
        assert_eq!(store.voices[0].name, "fine");
        assert_eq!(problems.len(), 2, "{problems:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_round_trip_and_damage_is_reported() {
        let dir = folder("settings");
        let path = dir.join(SETTINGS_FILE);
        assert_eq!(
            Settings::load(&path).expect("missing is default"),
            Settings::default()
        );
        let settings = Settings {
            input: Some(String::from("Microphone (USB)")),
            output: Some(String::from("CABLE Input")),
            voice: Some(String::from("cowboy")),
            input_gain_db: 6.0,
            gate_db: Some(-45.0),
            key_gate: true,
            ..Settings::default()
        };
        settings.save(&path).expect("save");
        assert_eq!(Settings::load(&path).expect("load"), settings);
        std::fs::write(
            &path,
            r#"{"input_gain_db": 500, "gate_db": -500, "extra": 1}"#,
        )
        .expect("write");
        let clamped = Settings::load(&path).expect("unknown fields are ignored");
        assert_eq!(clamped.input_gain_db.to_bits(), 24.0_f32.to_bits());
        assert_eq!(clamped.gate_db, Some(-80.0));
        std::fs::write(&path, "][").expect("write");
        assert!(Settings::load(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn identifiers_are_safe_file_names() {
        assert_eq!(identifier("Ring Announcer"), "ring-announcer");
        assert_eq!(identifier("  ../..\\Evil: Name?  "), "evil-name");
        assert_eq!(identifier("Ünïcode 9000"), "n-code-9000");
        assert_eq!(identifier("!!!"), "");
    }
}
