#![windows_subsystem = "windows"]

#[cfg(test)]
mod accessibility;

mod audio;
mod design;
mod keyboard;
mod mapping;
mod midi;
mod osc;
mod store;

use audio::{Controls, Devices, Endpoint, Live, Recording, Route, Session};
use design::{caption, card, heading, sound, BG, INK, LILAC, MINT, MUTED};
use egui::{vec2, Align, Button, Frame, Layout, RichText, Ui};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc, RwLock};
use std::time::Duration;
use store::{Settings, Store, DEFAULT_GATE_DB, GAIN_RANGE_DB, GATE_RANGE_DB};
use voxforge_dsp::param::Group;
use voxforge_dsp::preset::{Category, Engine, Scale, Texture, Waveform, KEY_NAMES};
use voxforge_dsp::{validate, wav, Input, Param, PlayedKeys, Preset, Vocoder};

use design::{CONTROL_HEIGHT, GAP, PANEL_GAP};

const WIDE_LAYOUT: f32 = 740.0;
const METER_INTERVAL: Duration = Duration::from_millis(40);
const IDLE_INTERVAL: Duration = Duration::from_secs(2);
const METER_DECAY: f32 = 0.78;
const DEMO_LABEL: &str = "Demo voice · no mic needed";
const MONITOR_OFF: &str = "Off";
const DB_PER_DECADE: f32 = 20.0;
const MILLIS: f32 = 1000.0;
const DEFAULT_VOICE: &str = "deeper-voice";
const MAX_TAKES: u16 = 9999;
const CRASH_LOG: &str = "crash.log";

#[derive(Clone, PartialEq, Eq)]
enum Source {
    Mic(cpal::DeviceId),
    Demo,
}

fn linear(db: f32) -> f32 {
    10.0_f32.powf(db / DB_PER_DECADE)
}

struct App {
    store: Store,
    settings: Settings,
    remote: osc::Remote,
    mapping: mapping::Mapping,
    midi: midi::Midi,
    keyboard: keyboard::Keyboard,
    library: Vec<Preset>,
    voice: Preset,
    controls: Controls,
    live: Arc<Live>,
    category: Category,
    search: String,
    save_name: String,
    devices: Devices,
    source: Option<Source>,
    destination: Option<cpal::DeviceId>,
    monitor: Option<cpal::DeviceId>,
    session: Option<Session>,
    recording: Option<Recording>,
    last_take: Option<PathBuf>,
    conversion: Option<mpsc::Receiver<Result<String, String>>>,
    levels: (f32, f32),
    status: String,
    error: bool,
}

impl App {
    /// Open the studio with the user's saved voices, settings and devices.
    fn new() -> Self {
        let mut problems = Vec::new();
        let store = match store::data_dir() {
            Some(dir) => {
                let (store, skipped) = Store::open(dir);
                problems.extend(skipped);
                store
            }
            None => Store::in_memory(),
        };
        let settings = store
            .settings_path()
            .map(|path| Settings::load(&path))
            .transpose()
            .unwrap_or_else(|e| {
                problems.push(e);
                None
            })
            .unwrap_or_default();
        let midi = midi::Midi::new(settings.midi.as_deref());
        let mut app = Self::assemble(store, settings, midi);
        app.refresh();
        if !problems.is_empty() {
            app.message(Err(problems.join(" ")));
        }
        app
    }

    /// A studio with no files, devices or MIDI ports. Used by tests.
    #[cfg(test)]
    fn detached() -> Self {
        Self::assemble(
            Store::in_memory(),
            Settings::default(),
            midi::Midi::default(),
        )
    }

    fn assemble(store: Store, settings: Settings, midi: midi::Midi) -> Self {
        let library: Vec<Preset> = Preset::all().iter().chain(&store.voices).cloned().collect();
        let voice = settings
            .voice
            .as_deref()
            .and_then(|name| library.iter().find(|v| v.name == name))
            .or_else(|| library.iter().find(|v| v.name == DEFAULT_VOICE))
            .unwrap_or(&library[0])
            .clone();
        midi.state.gate.store(settings.key_gate, Ordering::Relaxed);
        let live = Arc::new(Live::default());
        let app = Self {
            mapping: mapping::Mapping::load(store.dir()),
            store,
            remote: osc::Remote::default(),
            midi,
            keyboard: keyboard::Keyboard::default(),
            library,
            controls: Arc::new(RwLock::new(Arc::new(voice.clone()))),
            category: voice.category,
            voice,
            live,
            search: String::new(),
            save_name: String::new(),
            devices: Devices::default(),
            source: settings.demo.then_some(Source::Demo),
            destination: None,
            monitor: None,
            session: None,
            recording: None,
            last_take: None,
            conversion: None,
            levels: (0.0, 0.0),
            status: String::new(),
            error: false,
            settings,
        };
        app.apply_input();
        app
    }

    fn message(&mut self, result: Result<String, String>) {
        (self.error, self.status) = match result {
            Ok(s) => (false, s),
            Err(s) => (true, s),
        };
    }

    fn apply_input(&self) {
        self.live.set_input(Input {
            gain: linear(self.settings.input_gain_db),
            gate: self.settings.gate_db.map_or(0.0, linear),
        });
    }

    /// Record the devices the performer just picked. A device that Windows
    /// substituted for an unplugged one is never written over the choice.
    fn remember_devices(&mut self) {
        let name = |list: &[Endpoint], id: &Option<cpal::DeviceId>| {
            list.iter()
                .find(|d| Some(&d.id) == id.as_ref())
                .map(|d| d.name.clone())
        };
        self.settings.demo = self.source == Some(Source::Demo);
        if let Some(Source::Mic(id)) = &self.source {
            self.settings.input = name(&self.devices.inputs, &Some(id.clone()));
        }
        self.settings.output = name(&self.devices.outputs, &self.destination);
        self.settings.monitor = name(&self.devices.outputs, &self.monitor);
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if let Some(path) = self.store.settings_path() {
            if let Err(e) = self.settings.save(&path) {
                self.message(Err(e));
            }
        }
    }

    /// Write the voice and keyboard choices to disk when they changed.
    fn remember(&mut self) {
        let mut next = self.settings.clone();
        next.voice = Some(self.voice.name.clone());
        next.midi.clone_from(&self.midi.wanted);
        next.key_gate = self.midi.state.gate.load(Ordering::Relaxed);
        if next == self.settings {
            return;
        }
        self.settings = next;
        self.save_settings();
    }

    fn refresh(&mut self) {
        match Devices::scan() {
            Ok(devices) => {
                let by_name = |list: &[Endpoint], wanted: &Option<String>| {
                    wanted
                        .as_ref()
                        .and_then(|name| list.iter().find(|d| &d.name == name))
                        .map(|d| d.id.clone())
                };
                let known =
                    |list: &[Endpoint], id: &cpal::DeviceId| list.iter().any(|d| &d.id == id);
                match &self.source {
                    Some(Source::Mic(id)) if known(&devices.inputs, id) => {}
                    Some(Source::Demo) => {}
                    _ => {
                        self.source = by_name(&devices.inputs, &self.settings.input)
                            .or_else(|| devices.default_input.clone())
                            .map(Source::Mic);
                    }
                }
                if !self
                    .destination
                    .as_ref()
                    .is_some_and(|id| known(&devices.outputs, id))
                {
                    self.destination = by_name(&devices.outputs, &self.settings.output)
                        .or_else(|| devices.default_output.clone());
                }
                if !self
                    .monitor
                    .as_ref()
                    .is_some_and(|id| known(&devices.outputs, id))
                {
                    self.monitor = by_name(&devices.outputs, &self.settings.monitor);
                }
                self.devices = devices;
                self.message(Ok(String::new()));
            }
            Err(e) => self.message(Err(format!("Device scan failed. {e}"))),
        }
    }

    fn publish(&mut self) {
        let failed = match self.controls.write() {
            Ok(mut current) => {
                *current = Arc::new(self.voice.clone());
                false
            }
            Err(_) => true,
        };
        if failed {
            self.stop();
            self.message(Err("Voice controls unavailable. Reopen VoxForge.".into()));
        }
    }

    fn select(&mut self, voice: Preset) {
        self.mapping.rearm();
        self.category = voice.category;
        self.voice = voice;
        self.publish();
        self.remember();
    }

    fn rebuild_library(&mut self) {
        self.library = Preset::all()
            .iter()
            .chain(&self.store.voices)
            .cloned()
            .collect();
    }

    fn start(&mut self) -> Result<String, String> {
        let input = match &self.source {
            Some(Source::Demo) => None,
            Some(Source::Mic(id)) => Some(
                self.devices
                    .inputs
                    .iter()
                    .find(|d| &d.id == id)
                    .ok_or("Microphone disconnected. Refresh devices and choose an input.")?,
            ),
            None => return Err("Choose a microphone or the demo voice.".into()),
        };
        let find = |id: &Option<cpal::DeviceId>| {
            self.devices
                .outputs
                .iter()
                .find(|d| Some(&d.id) == id.as_ref())
        };
        let output = find(&self.destination).ok_or("Choose an available destination.")?;
        let feeds_itself = |d: &Endpoint| audio::is_cable_playback(&d.name);
        if input.is_some_and(|d| audio::is_cable_capture(&d.name))
            && (feeds_itself(output) || find(&self.monitor).is_some_and(feeds_itself))
        {
            return Err(
                "This route feeds the cable into itself. Choose your microphone or the demo voice."
                    .into(),
            );
        }
        self.apply_input();
        self.session = Some(Session::start(&Route {
            input,
            output,
            monitor: find(&self.monitor),
            controls: &self.controls,
            performance: &self.midi.state,
            live: &self.live,
        })?);
        Ok(String::new())
    }

    fn stop(&mut self) {
        // Ending the session lets the recorder close its file.
        self.session = None;
        self.finish_take();
        self.levels = (0.0, 0.0);
    }

    fn finish_take(&mut self) {
        let Some(take) = self.recording.take() else {
            return;
        };
        let path = take.path.clone();
        let rate = self.session.as_ref().map(|s| s.rates.0);
        match take.finish() {
            Ok(frames) => {
                #[allow(clippy::cast_precision_loss)] // Shown to one decimal place.
                let seconds = rate.map_or(String::new(), |rate| {
                    format!(" ({:.1} s)", frames as f32 / rate as f32)
                });
                self.message(Ok(format!("Saved {}{seconds}.", path.display())));
                self.last_take = Some(path);
            }
            Err(e) => self.message(Err(e)),
        }
    }

    fn take_path(&self) -> Result<PathBuf, String> {
        let folder = store::recordings_dir().ok_or("Your Music folder could not be found.")?;
        std::fs::create_dir_all(&folder)
            .map_err(|e| format!("Create {}: {e}", folder.display()))?;
        // The identifier holds only letters, digits, hyphens and underscores,
        // so it is always a valid file name. A title may not be.
        (1..=MAX_TAKES)
            .map(|n| folder.join(format!("{}-take-{n:03}.wav", self.voice.name)))
            .find(|path| !path.exists())
            .ok_or_else(|| String::from("The recordings folder is full of takes for this voice."))
    }

    fn toggle_recording(&mut self) {
        if self.recording.is_some() {
            self.finish_take();
            return;
        }
        let started = self.take_path().and_then(|path| {
            self.session
                .as_ref()
                .ok_or_else(|| String::from("Start the live session first."))?
                .record(&path)
        });
        match started {
            Ok(take) => {
                self.message(Ok(format!("Recording to {}", take.path.display())));
                self.recording = Some(take);
            }
            Err(e) => self.message(Err(e)),
        }
    }

    fn convert_file(&mut self) {
        let Some(input) = rfd::FileDialog::new()
            .set_title("Choose a WAV recording to convert")
            .add_filter("WAV audio", &["wav"])
            .pick_file()
        else {
            return;
        };
        let suggested = format!(
            "{}-{}.wav",
            input.file_stem().unwrap_or_default().to_string_lossy(),
            self.voice.name
        );
        let Some(output) = rfd::FileDialog::new()
            .set_title("Save the converted recording")
            .add_filter("WAV audio", &["wav"])
            .set_file_name(suggested)
            .save_file()
        else {
            return;
        };
        if input == output {
            self.message(Err("Choose a different file name for the result.".into()));
            return;
        }
        let voice = self.voice.clone();
        let settings = Input {
            gain: linear(self.settings.input_gain_db),
            gate: self.settings.gate_db.map_or(0.0, linear),
        };
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("voxforge-convert".into())
            .spawn(move || {
                let result = wav::convert(&input, &output, &voice, settings, PlayedKeys::default())
                    .map(|()| format!("Saved {}.", output.display()));
                let _ = tx.send(result);
            });
        match spawned {
            Ok(_) => {
                self.conversion = Some(rx);
                self.message(Ok("Converting…".into()));
            }
            Err(e) => self.message(Err(format!("Start conversion: {e}"))),
        }
    }

    fn save_voice(&mut self) {
        let title = self.save_name.trim().to_owned();
        let name = store::identifier(&title);
        if name.is_empty() {
            self.message(Err(
                "Type a name for your voice using letters or digits.".into()
            ));
            return;
        }
        let mut voice = self.voice.clone();
        voice.name = name;
        voice.title = title;
        voice.category = Category::Custom;
        match self.store.save(&voice) {
            Ok(()) => {
                self.rebuild_library();
                self.message(Ok(format!(
                    "Saved “{}” to My voices.",
                    voice.display_title()
                )));
                self.save_name.clear();
                self.select(voice);
            }
            Err(e) => self.message(Err(e)),
        }
    }

    fn delete_voice(&mut self) {
        let title = self.voice.display_title();
        match self.store.delete(&self.voice.name) {
            Ok(()) => {
                self.mapping.forget(&self.voice.name);
                self.rebuild_library();
                let fallback = self.library[0].clone();
                self.select(fallback);
                self.message(Ok(format!("Deleted “{title}”.")));
            }
            Err(e) => self.message(Err(e)),
        }
    }

    fn import_voice(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Import a voice file")
            .add_filter("VoxForge voice", &["json"])
            .pick_file()
        else {
            return;
        };
        let imported = store::read_voice(&path).and_then(|mut voice| {
            if Preset::by_name(&voice.name).is_some() {
                // Keep the built-in voice and file the import beside it.
                voice.title = format!("{} (imported)", voice.display_title());
                voice.name = format!("{}-imported", voice.name);
            }
            self.store.save(&voice).map(|()| voice)
        });
        match imported {
            Ok(voice) => {
                self.rebuild_library();
                self.message(Ok(format!("Imported “{}”.", voice.display_title())));
                self.select(voice);
            }
            Err(e) => self.message(Err(format!("Import failed: {e}"))),
        }
    }

    fn export_voice(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export this voice")
            .add_filter("VoxForge voice", &["json"])
            .set_file_name(format!("{}.json", self.voice.name))
            .save_file()
        else {
            return;
        };
        let written = validate(&self.voice)
            .map_err(|e| e.to_string())
            .and_then(|()| serde_json::to_vec_pretty(&self.voice).map_err(|e| e.to_string()))
            .and_then(|data| store::write_atomic(&path, &data).map_err(|e| e.to_string()));
        self.message(match written {
            Ok(()) => Ok(format!("Exported {}.", path.display())),
            Err(e) => Err(format!("Export failed: {e}")),
        });
    }

    fn observe(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.conversion.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.conversion = None;
            self.message(result);
        }
        if self.recording.as_ref().is_some_and(Recording::finished) {
            self.finish_take();
        }
        let Some(session) = &self.session else {
            return;
        };
        let peak = session.meters.peaks();
        self.levels = (
            peak.0.max(self.levels.0 * METER_DECAY),
            peak.1.max(self.levels.1 * METER_DECAY),
        );
        let mut fatal = None;
        let mut notice = None;
        for event in session.events.try_iter() {
            match event {
                audio::Event::Fatal(message) => {
                    fatal = Some(message);
                    break;
                }
                audio::Event::Notice(message) => notice = Some(message),
            }
        }
        if let Some(message) = fatal {
            self.stop();
            self.message(Err(format!("The session stopped. {message}")));
        } else if let Some(message) = notice {
            self.message(Ok(message));
        }
        ctx.request_repaint_after(METER_INTERVAL);
    }

    fn library_ui(&mut self, ui: &mut Ui) {
        heading(ui, "Voice library");
        let label = caption(ui, "Search voices");
        ui.add_sized(
            [ui.available_width().min(340.0), CONTROL_HEIGHT],
            egui::TextEdit::singleline(&mut self.search).hint_text("Name or description"),
        )
        .labelled_by(label.id);
        let query = self.search.trim().to_lowercase();
        if query.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for category in Category::ALL {
                    if self.library.iter().any(|v| v.category == category) {
                        ui.selectable_value(&mut self.category, category, category.label());
                    }
                }
            });
        }
        ui.add_space(2.0);
        let voices: Vec<Preset> = self
            .library
            .iter()
            .filter(|v| {
                if query.is_empty() {
                    v.category == self.category
                } else {
                    [&v.name, &v.title, &v.tagline, &v.description]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&query))
                }
            })
            .cloned()
            .collect();
        if voices.is_empty() {
            caption(ui, "No voice matches that search.");
        }
        let columns: u16 = if ui.available_width() >= 570.0 {
            3
        } else if ui.available_width() >= 302.0 {
            2
        } else {
            1
        };
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - gap * f32::from(columns - 1)) / f32::from(columns);
        let mut pick = None;
        for row in voices.chunks(usize::from(columns)) {
            ui.horizontal(|ui| {
                for voice in row {
                    let selected = self.voice.name == voice.name;
                    if design::preset_button(ui, &sound(voice), selected, width).clicked() {
                        pick = Some(voice.clone());
                    }
                }
            });
        }
        if let Some(next) = pick {
            self.select(next);
        }
    }

    fn voice_files_ui(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let label = caption(ui, "Save as");
            ui.add_sized(
                [180.0, CONTROL_HEIGHT],
                egui::TextEdit::singleline(&mut self.save_name).hint_text("Name your voice"),
            )
            .labelled_by(label.id);
            if ui.button("Save voice").clicked() {
                self.save_voice();
            }
            if ui
                .button("Reset")
                .on_hover_text("Return this voice to its saved settings")
                .clicked()
            {
                if let Some(original) = self.library.iter().find(|v| v.name == self.voice.name) {
                    let original = original.clone();
                    self.select(original);
                }
            }
            if ui.button("Import…").clicked() {
                self.import_voice();
            }
            if ui.button("Export…").clicked() {
                self.export_voice();
            }
            if self.voice.category == Category::Custom
                && self.store.voices.iter().any(|v| v.name == self.voice.name)
                && ui.button("Delete voice").clicked()
            {
                self.delete_voice();
            }
        });
    }

    fn controls_ui(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::CollapsingHeader::new(RichText::new("Voice controls").strong().size(17.0))
                .id_salt("tune")
                .show_unindented(ui, |ui| {
                    let mut changed = self.choices_ui(ui);
                    for group in Group::ALL {
                        let params: Vec<Param> = Param::ALL
                            .into_iter()
                            .filter(|p| p.spec().group == group && p.applies(self.voice.engine))
                            .collect();
                        if params.is_empty() {
                            continue;
                        }
                        ui.add_space(GAP / 2.0);
                        ui.label(RichText::new(group.label()).strong().color(LILAC));
                        for param in params {
                            changed |= slider(ui, param, &mut self.voice);
                        }
                    }
                    if changed {
                        self.mapping.rearm();
                        self.publish();
                    }
                    ui.separator();
                    self.voice_files_ui(ui);
                });
        });
    }

    /// Engine, layer, waveform and scale pickers. Returns whether one changed.
    fn choices_ui(&mut self, ui: &mut Ui) -> bool {
        let before = self.voice.clone();
        let voice = &mut self.voice;
        choice(ui, "Voice engine", &mut voice.engine, &Engine::ALL, |e| {
            e.label()
        });
        if voice.engine != Engine::Vocal {
            choice(ui, "Layer", &mut voice.texture, &Texture::ALL, |t| {
                t.label()
            });
        }
        if matches!(voice.engine, Engine::Vocoder | Engine::Tracked) {
            choice(
                ui,
                "Carrier wave",
                &mut voice.waveform,
                &Waveform::ALL,
                |w| w.label(),
            );
        }
        if Param::Tune.applies(voice.engine) {
            choice(ui, "Scale", &mut voice.tune_scale, &Scale::ALL, |s| {
                s.label()
            });
            let keys: Vec<u8> = (0..12).collect();
            choice(ui, "Key", &mut voice.tune_key, &keys, |k| {
                KEY_NAMES[usize::from(*k)]
            });
        }
        *voice != before
    }

    fn devices_ui(&mut self, ui: &mut Ui) {
        let before = (
            self.source.clone(),
            self.destination.clone(),
            self.monitor.clone(),
        );
        self.device_pickers(ui);
        if before
            != (
                self.source.clone(),
                self.destination.clone(),
                self.monitor.clone(),
            )
        {
            self.remember_devices();
        }
    }

    fn device_pickers(&mut self, ui: &mut Ui) {
        let input_text = match &self.source {
            Some(Source::Demo) => DEMO_LABEL,
            Some(Source::Mic(id)) => self
                .devices
                .inputs
                .iter()
                .find(|d| &d.id == id)
                .map_or("Disconnected · choose input", |d| d.name.as_str()),
            None => "Choose input",
        };
        let label = caption(ui, "Input source");
        egui::ComboBox::from_id_salt("source")
            .width(ui.available_width())
            .selected_text(input_text)
            .truncate()
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.source, Some(Source::Demo), DEMO_LABEL);
                for d in &self.devices.inputs {
                    ui.selectable_value(&mut self.source, Some(Source::Mic(d.id.clone())), &d.name);
                }
            })
            .response
            .labelled_by(label.id);
        let name_of = |id: &Option<cpal::DeviceId>, missing: &'static str| {
            self.devices
                .outputs
                .iter()
                .find(|d| Some(&d.id) == id.as_ref())
                .map_or(missing, |d| d.name.as_str())
                .to_owned()
        };
        let label = caption(ui, "Send output to");
        let chosen = name_of(&self.destination, "Choose destination");
        egui::ComboBox::from_id_salt("destination")
            .width(ui.available_width())
            .selected_text(chosen)
            .truncate()
            .show_ui(ui, |ui| {
                for d in &self.devices.outputs {
                    ui.selectable_value(&mut self.destination, Some(d.id.clone()), &d.name);
                }
            })
            .response
            .labelled_by(label.id);
        let label = caption(ui, "Also hear it on");
        let chosen = name_of(&self.monitor, MONITOR_OFF);
        egui::ComboBox::from_id_salt("monitor")
            .width(ui.available_width())
            .selected_text(chosen)
            .truncate()
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.monitor, None, MONITOR_OFF);
                for d in &self.devices.outputs {
                    ui.selectable_value(&mut self.monitor, Some(d.id.clone()), &d.name);
                }
            })
            .response
            .labelled_by(label.id);
    }

    fn choose_cable(&mut self) {
        if let Some(cable) = self.devices.virtual_cable() {
            let id = cable.id.clone();
            // Keep listening on the device that was the destination until now.
            if self.monitor.is_none() && self.destination.as_ref() != Some(&id) {
                self.monitor.clone_from(&self.destination);
            }
            self.destination = Some(id);
            self.remember_devices();
            self.message(Ok(
                "In the other app, choose CABLE Output as its microphone.".into(),
            ));
        } else {
            self.message(Err(String::from(
                "No virtual cable found. Install VB-CABLE, restart VoxForge, then choose this again.",
            )));
        }
    }

    fn session_ui(&mut self, ui: &mut Ui) {
        ui.set_min_width(ui.available_width());
        heading(ui, "Audio session");
        let live = self.session.is_some();
        ui.add_enabled_ui(!live, |ui| self.devices_ui(ui));
        let to_cable = self
            .devices
            .virtual_cable()
            .is_some_and(|d| Some(&d.id) == self.destination.as_ref());
        caption(
            ui,
            if to_cable {
                "In the other app, choose CABLE Output as its microphone."
            } else {
                "Use headphones to hear your voice without feedback."
            },
        );
        if live {
            caption(ui, "Stop live to change devices.");
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Use in other apps")
                    .on_hover_text(
                        "Send the changed voice to a virtual cable for Discord, OBS, games or a recorder",
                    )
                    .clicked()
                {
                    self.choose_cable();
                }
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
            });
        }
        ui.add_space(GAP / 2.0);
        let label = if live { "Stop live" } else { "Start live" };
        let fill = if live { MINT } else { LILAC };
        if ui
            .add_sized(
                [ui.available_width(), 44.0],
                Button::new(RichText::new(label).color(INK).strong().size(16.0)).fill(fill),
            )
            .clicked()
        {
            if live {
                self.stop();
                if !self.error {
                    self.message(Ok(String::new()));
                }
            } else {
                let result = self.start();
                self.message(result);
            }
        }
        if !self.status.is_empty() {
            let announcement =
                ui.colored_label(if self.error { design::ERROR } else { MINT }, &self.status);
            ui.ctx().accesskit_node_builder(announcement.id, |node| {
                node.set_live(egui::accesskit::Live::Polite);
            });
        }
        ui.add_space(GAP / 2.0);
        ui.separator();
        design::meter(ui, "Input level", self.levels.0);
        design::meter(ui, "Output level", self.levels.1);
        if let Some(s) = &mut self.session {
            #[allow(clippy::cast_precision_loss)] // Shown as whole milliseconds.
            let engine = Vocoder::latency_frames(&self.voice, s.rates.0 as f32) as f32 * MILLIS
                / s.rates.0 as f32;
            caption(
                ui,
                &format!(
                    "{} Hz in · {} Hz out · voice delay {engine:.0} ms + {} ms buffer",
                    s.rates.0,
                    s.rates.1,
                    s.meters.reserve_ms()
                ),
            );
            let gaps = s.gaps();
            if gaps > 0 {
                caption(
                    ui,
                    &format!(
                        "Short audio gaps so far: {gaps}. Close heavy apps if you hear clicks."
                    ),
                );
            }
        }
        ui.separator();
        self.microphone_ui(ui);
        ui.separator();
        self.recording_ui(ui);
    }

    fn microphone_ui(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Microphone").strong());
        let mut changed = level_slider(
            ui,
            "Input gain",
            &mut self.settings.input_gain_db,
            GAIN_RANGE_DB,
        );
        let mut gated = self.settings.gate_db.is_some();
        if ui
            .checkbox(&mut gated, "Noise gate")
            .on_hover_text("Mute the microphone between phrases to remove room noise")
            .changed()
        {
            self.settings.gate_db = gated.then_some(DEFAULT_GATE_DB);
            changed = true;
        }
        if let Some(threshold) = &mut self.settings.gate_db {
            changed |= level_slider(ui, "Gate opens above", threshold, GATE_RANGE_DB);
        }
        let mut bypass = self.live.bypass.load(Ordering::Relaxed);
        if ui
            .checkbox(&mut bypass, "Bypass · hear the original voice")
            .changed()
        {
            self.live.bypass.store(bypass, Ordering::Relaxed);
        }
        if changed {
            self.apply_input();
            self.save_settings();
        }
    }

    fn recording_ui(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Recording").strong());
        ui.horizontal_wrapped(|ui| {
            let taping = self.recording.is_some();
            let label = if taping { "Stop recording" } else { "Record" };
            if ui
                .add_enabled(self.session.is_some(), Button::new(label))
                .on_disabled_hover_text("Start the live session first")
                .clicked()
            {
                self.toggle_recording();
            }
            if ui
                .add_enabled(self.conversion.is_none(), Button::new("Convert a file…"))
                .on_hover_text("Apply the selected voice to a WAV recording")
                .clicked()
            {
                self.convert_file();
            }
            if ui.button("Open folder").clicked() {
                self.open_recordings();
            }
        });
        if self.recording.is_some() {
            caption(ui, "● Recording the changed voice");
        } else if let Some(path) = &self.last_take {
            caption(
                ui,
                &format!(
                    "Last take: {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
            );
        }
    }

    fn open_recordings(&mut self) {
        let opened = store::recordings_dir()
            .ok_or_else(|| String::from("Your Music folder could not be found."))
            .and_then(|folder| {
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                std::process::Command::new("explorer")
                    .arg(&folder)
                    .spawn()
                    .map_err(|e| e.to_string())
            });
        if let Err(e) = opened {
            self.message(Err(format!("Open recordings folder: {e}")));
        }
    }

    fn voices_ui(&mut self, ui: &mut Ui) {
        design::cover(ui, &sound(&self.voice));
        ui.add_space(12.0);
        self.library_ui(ui);
        ui.add_space(6.0);
    }

    fn midi_ui(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::CollapsingHeader::new("MIDI assignments")
                .id_salt("midi-map")
                .show_unindented(ui, |ui| self.mapping.show(ui, &self.voice));
        });
    }
}

fn choice<T: PartialEq + Clone>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    options: &[T],
    name: impl Fn(&T) -> &'static str,
) {
    ui.horizontal(|ui| {
        let width = ui.available_width();
        let label_width = (width * 0.32).clamp(76.0, 132.0);
        let text = ui.add_sized(
            [label_width, CONTROL_HEIGHT],
            egui::Label::new(label).halign(Align::Min),
        );
        egui::ComboBox::from_id_salt(label)
            .width((width - label_width - 2.0 * GAP).max(80.0))
            .selected_text(name(value))
            .show_ui(ui, |ui| {
                for option in options {
                    ui.selectable_value(value, option.clone(), name(option));
                }
            })
            .response
            .labelled_by(text.id);
    });
}

fn slider_row(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    logarithmic: bool,
) -> bool {
    let width = ui.available_width();
    let label_width = (width * 0.32).clamp(76.0, 132.0);
    let readout_width = 70.0;
    ui.horizontal(|ui| {
        let label_response = ui.add_sized(
            [label_width, CONTROL_HEIGHT],
            egui::Label::new(label).halign(Align::Min),
        );
        ui.spacing_mut().slider_width = (width - label_width - readout_width - 3.0 * GAP).max(40.0);
        let slider = ui
            .add(
                egui::Slider::new(value, range.clone())
                    .show_value(false)
                    .logarithmic(logarithmic),
            )
            .labelled_by(label_response.id);
        let span = range.end() - range.start();
        let number = ui.add_sized(
            [readout_width, CONTROL_HEIGHT],
            egui::DragValue::new(value)
                .range(range)
                .speed(f64::from(span) / 200.0)
                .suffix(suffix)
                .max_decimals(if span > 50.0 { 0 } else { 2 }),
        );
        ui.ctx()
            .accesskit_node_builder(number.id, |n| n.set_label(format!("{label} value")));
        slider.changed() || number.changed()
    })
    .inner
}

fn slider(ui: &mut Ui, param: Param, voice: &mut Preset) -> bool {
    let spec = param.spec();
    let mut value = param.get(voice);
    // Frequencies and times read naturally on a logarithmic track.
    let logarithmic = matches!(spec.unit, " Hz" | " ms");
    let changed = slider_row(
        ui,
        spec.label,
        &mut value,
        spec.min..=spec.max,
        spec.unit,
        logarithmic,
    );
    if changed {
        param.set(voice, value);
    }
    changed
}

fn level_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    slider_row(ui, label, value, range, " dB", false)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.observe(ui.ctx());
        let events = self.midi.poll();
        let before = self.voice.name.clone();
        if self
            .remote
            .tick(&self.library, &mut self.voice, self.levels)
        {
            if self.voice.name != before {
                self.category = self.voice.category;
            }
            self.mapping.rearm();
            self.publish();
        }
        let (moved, pick) = self.mapping.apply(&events, &mut self.voice, &self.library);
        if let Some(voice) = pick {
            self.select(voice);
        } else if moved {
            self.publish();
        }
        let busy = self.midi.selected.is_some()
            || self.remote.active()
            || self.conversion.is_some()
            || self.recording.is_some();
        ui.ctx()
            .request_repaint_after(if busy { METER_INTERVAL } else { IDLE_INTERVAL });
        self.draw(ui);
        self.remember();
    }
}

impl App {
    fn draw(&mut self, ui: &mut Ui) {
        let margin = if ui.available_width() < 550.0 { 16 } else { 24 };
        Frame::new().fill(BG).inner_margin(margin).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                design::brand(ui);
                if ui.available_width() > 260.0 {
                    ui.separator();
                    caption(ui, "Live voice changer");
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (label, color) = if self.session.is_some() {
                        ("●  Live", MINT)
                    } else {
                        ("○  Standby", MUTED)
                    };
                    ui.label(RichText::new(label).color(color).size(14.0));
                });
            });
            ui.add_space(GAP);
            ui.separator();
            ui.add_space(GAP);
            egui::ScrollArea::vertical()
                .id_salt("studio")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width();
                    if width >= WIDE_LAYOUT {
                        let sidebar = (width * 0.34).clamp(278.0, 380.0);
                        let main = width - sidebar - PANEL_GAP;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = PANEL_GAP;
                            ui.allocate_ui_with_layout(
                                vec2(main, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(main);
                                    ui.spacing_mut().item_spacing.x = GAP;
                                    self.voices_ui(ui);
                                },
                            );
                            ui.allocate_ui_with_layout(
                                vec2(sidebar, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(sidebar);
                                    ui.spacing_mut().item_spacing.x = GAP;
                                    card().show(ui, |ui| self.session_ui(ui));
                                },
                            );
                        });
                    } else {
                        self.voices_ui(ui);
                        ui.add_space(GAP / 2.0);
                        card().show(ui, |ui| self.session_ui(ui));
                    }
                    ui.add_space(GAP / 2.0);
                    self.controls_ui(ui);
                    let old_port = self.midi.selected.clone();
                    self.keyboard
                        .show(ui, &mut self.midi, self.voice.engine != Engine::Vocal);
                    if self.midi.selected != old_port {
                        self.mapping.rearm();
                    }
                    self.midi_ui(ui);
                    self.remote.show(ui);
                });
        });
    }
}

/// Leave a record of an unexpected failure, since the app has no console.
fn install_crash_log() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(path) = store::data_dir().map(|dir| dir.join(CRASH_LOG)) {
            let thread = std::thread::current();
            let entry = format!(
                "VoxForge {} on thread {}: {info}\n",
                env!("CARGO_PKG_VERSION"),
                thread.name().unwrap_or("unnamed")
            );
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .and_then(|mut file| std::io::Write::write_all(&mut file, entry.as_bytes()));
        }
        previous(info);
    }));
}

fn main() -> eframe::Result<()> {
    install_crash_log();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1060.0, 880.0])
        .with_min_inner_size([340.0, 420.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "VoxForge · Live voice changer",
        options,
        Box::new(|cc| {
            design::configure(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}
