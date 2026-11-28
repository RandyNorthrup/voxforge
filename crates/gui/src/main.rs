#![windows_subsystem = "windows"]

#[cfg(test)]
mod accessibility;

mod audio;
mod design;
mod keyboard;
mod mapping;
mod midi;
mod osc;

use audio::{Controls, Devices, Session};
use design::{caption, card, heading, sound, BG, INK, LILAC, MINT, MUTED};
use egui::{vec2, Align, Button, Frame, Layout, RichText, Ui};
use std::ops::RangeInclusive;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use voxforge_dsp::preset::Engine;
use voxforge_dsp::{validate, Preset};

use design::{CONTROL_HEIGHT, GAP, PANEL_GAP};

const CUSTOM_FILE: &str = "custom.json";
const WIDE_LAYOUT: f32 = 740.0;
const METER_INTERVAL: Duration = Duration::from_millis(40);
const DEMO_LABEL: &str = "Demo voice · no mic needed";

#[derive(Clone, PartialEq, Eq)]
enum Source {
    Mic(cpal::DeviceId),
    Demo,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Collection {
    Machines,
    People,
    Creatures,
    Studio,
}

impl Collection {
    fn for_preset(p: &Preset) -> Self {
        if p.is_human_sketch() {
            return Self::People;
        }
        match p.name.as_str() {
            "robot" | "android" | "arcade" | "mission-control" | "synth-choir" => Self::Machines,
            "alien" | "monster" | "deep-monster" | "goblin" | "wraith" | "dragon" | "pixie" => {
                Self::Creatures
            }
            _ => Self::Studio,
        }
    }
}

struct App {
    remote: osc::Remote,
    mapping: mapping::Mapping,
    midi: midi::Midi,
    keyboard: keyboard::Keyboard,
    factory: Vec<Preset>,
    voice: Preset,
    controls: Controls,
    collection: Collection,
    devices: Devices,
    source: Option<Source>,
    destination: Option<cpal::DeviceId>,
    session: Option<Session>,
    levels: (f32, f32),
    status: String,
    error: bool,
}

impl App {
    fn new() -> Self {
        let mut app = Self::with_midi(midi::Midi::new());
        app.refresh();
        app
    }

    fn with_midi(midi: midi::Midi) -> Self {
        let voice = Preset::robot();
        Self {
            remote: osc::Remote::default(),
            mapping: mapping::Mapping::load(),
            midi,
            keyboard: keyboard::Keyboard::default(),
            factory: Preset::all(),
            controls: Arc::new(RwLock::new(Arc::new(voice.clone()))),
            voice,
            collection: Collection::Machines,
            devices: Devices::default(),
            source: None,
            destination: None,
            session: None,
            levels: (0.0, 0.0),
            status: String::new(),
            error: false,
        }
    }

    fn message(&mut self, result: Result<String, String>) {
        (self.error, self.status) = match result {
            Ok(s) => (false, s),
            Err(s) => (true, s),
        };
    }

    fn refresh(&mut self) {
        match Devices::scan() {
            Ok(devices) => {
                if self.source.is_none() {
                    self.source = devices.default_input.clone().map(Source::Mic);
                }
                if self.destination.is_none() {
                    self.destination.clone_from(&devices.default_output);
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
            self.session = None;
            self.message(Err("Voice controls unavailable. Reopen VoxForge.".into()));
        }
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
        let out = self
            .devices
            .outputs
            .iter()
            .find(|d| Some(&d.id) == self.destination.as_ref())
            .ok_or("Choose an available destination.")?;
        if input.is_some_and(|d| d.name.to_ascii_lowercase().starts_with("cable output"))
            && out.name.to_ascii_lowercase().starts_with("cable input")
        {
            return Err(
                "This route feeds the cable into itself. Choose your microphone or the demo voice."
                    .into(),
            );
        }
        self.session = Some(Session::start(
            input,
            out,
            &self.controls,
            &self.midi.state,
        )?);
        Ok(String::new())
    }

    fn observe(&mut self, ctx: &egui::Context) {
        if let Some(session) = &self.session {
            let peak = session.meters.peaks();
            self.levels = (
                peak.0.max(self.levels.0 * 0.78),
                peak.1.max(self.levels.1 * 0.78),
            );
            let mut latest = None;
            for (fatal, message) in session.events.try_iter() {
                latest = Some((fatal, message));
                if fatal {
                    break;
                }
            }
            if let Some((fatal, message)) = latest {
                if fatal {
                    self.session = None;
                    self.levels = (0.0, 0.0);
                }
                self.message(Err(message));
            }
            ctx.request_repaint_after(METER_INTERVAL);
        }
    }

    fn library(&mut self, ui: &mut Ui) {
        heading(ui, &format!("Voice library · {}", self.factory.len()));
        ui.horizontal_wrapped(|ui| {
            for (value, label) in [
                (Collection::Machines, "Machines"),
                (Collection::People, "People"),
                (Collection::Creatures, "Creatures"),
                (Collection::Studio, "Studio vocals"),
            ] {
                ui.selectable_value(&mut self.collection, value, label);
            }
        });
        if self.collection == Collection::People {
            caption(
                ui,
                "Live vocoder sketches follow your pronunciation and timing.",
            );
        }
        ui.add_space(2.0);
        let voices: Vec<_> = self
            .factory
            .iter()
            .filter(|p| Collection::for_preset(p) == self.collection)
            .collect();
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
                for &p in row {
                    let selected = self.voice.name == p.name;
                    if design::preset_button(ui, sound(&p.name), selected, width).clicked() {
                        pick = Some(p.clone());
                    }
                }
            });
        }
        if let Some(next) = pick {
            self.mapping.rearm();
            self.voice = next;
            self.publish();
        }
    }

    fn tuning(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::CollapsingHeader::new(RichText::new("Fine tuning").strong().size(17.0))
                .id_salt("tune")
                .show_unindented(ui, |ui| {
                    let p = &mut self.voice;
                    let mut changed = false;
                    let previous = p.engine;
                    let label = caption(ui, "Voice engine");
                    egui::ComboBox::from_id_salt("engine")
                        .selected_text(match p.engine {
                            Engine::Vocoder => "Fixed carrier",
                            Engine::Tracked => "Pitch-following carrier",
                            Engine::Vocal => "Natural vocal",
                        })
                        .show_ui(ui, |ui| {
                            for (engine, label) in [
                                (Engine::Vocoder, "Fixed carrier"),
                                (Engine::Tracked, "Pitch-following carrier"),
                                (Engine::Vocal, "Natural vocal"),
                            ] {
                                ui.selectable_value(&mut p.engine, engine, label);
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    changed |= previous != p.engine;
                    if p.engine == Engine::Vocal {
                        changed |= slider(ui, "Presence", &mut p.formant, 0.5..=2.0, "×");
                    } else {
                        changed |= slider(ui, "Carrier pitch", &mut p.pitch, -12.0..=12.0, " st");
                        changed |= slider(ui, "Formant", &mut p.formant, 0.5..=2.0, "×");
                        changed |= slider(ui, "Brightness", &mut p.band_bias, -2.0..=2.0, "");
                        changed |= slider(ui, "Breath", &mut p.breath, 0.0..=1.0, "");
                        changed |= slider(ui, "Vibrato", &mut p.vibrato, 0.0..=1.0, "");
                        changed |= slider(ui, "Band gain", &mut p.band_gain, 0.0..=2.0, "×");
                        changed |= slider(ui, "Carrier gain", &mut p.carrier_gain, 0.0..=2.0, "×");
                    }
                    changed |= slider(ui, "Compression", &mut p.compression, 0.0..=1.0, "");
                    changed |= slider(ui, "Drive", &mut p.distortion, 0.0..=1.0, "");
                    changed |= slider(ui, "Chorus", &mut p.chorus, 0.0..=1.0, "");
                    changed |= slider(ui, "Dry mix", &mut p.dry_mix, 0.0..=1.0, "");
                    changed |= slider(ui, "Output gain", &mut p.output_gain, 0.0..=2.0, "×");
                    if changed {
                        self.mapping.rearm();
                        self.publish();
                    }
                    self.mapping.show(ui, &mut self.voice);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Save custom").clicked() {
                            let r = save_custom(&self.voice);
                            self.message(r);
                        }
                        if ui.button("Load custom").clicked() {
                            match load_custom() {
                                Ok(p) => {
                                    self.collection = Collection::for_preset(&p);
                                    self.mapping.rearm();
                                    self.voice = p;
                                    self.publish();
                                    self.message(Ok(format!("Loaded {CUSTOM_FILE}.")));
                                }
                                Err(e) => self.message(Err(e)),
                            }
                        }
                    });
                    caption(ui, "Custom settings use custom.json in the working folder.");
                });
        });
    }

    fn devices_ui(&mut self, ui: &mut Ui) {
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
        let label = caption(ui, "Send output to");
        let dest = self
            .devices
            .outputs
            .iter()
            .find(|d| Some(&d.id) == self.destination.as_ref());
        egui::ComboBox::from_id_salt("destination")
            .width(ui.available_width())
            .selected_text(dest.map_or("Choose destination", |d| d.name.as_str()))
            .truncate()
            .show_ui(ui, |ui| {
                for d in &self.devices.outputs {
                    ui.selectable_value(&mut self.destination, Some(d.id.clone()), &d.name);
                }
            })
            .response
            .labelled_by(label.id);
    }

    fn routing(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| self.session_controls(ui));
    }

    fn choose_cable(&mut self) {
        if let Some(cable) = self.devices.recording_cable() {
            self.destination = Some(cable.id.clone());
            self.message(Ok(String::new()));
        } else {
            self.message(Err(String::from("Choose a virtual cable as the destination. For VB-CABLE, install it and refresh devices. Select CABLE Output in the recorder.")));
        }
    }

    fn session_controls(&mut self, ui: &mut Ui) {
        ui.set_min_width(ui.available_width());
        heading(ui, "Audio session");
        let live = self.session.is_some();
        ui.add_enabled_ui(!live, |ui| self.devices_ui(ui));
        let recording = self
            .devices
            .recording_cable()
            .is_some_and(|d| Some(&d.id) == self.destination.as_ref());
        let help = if recording {
            "In your recorder, select CABLE Output as the microphone."
        } else {
            "Use headphones to hear your voice without feedback."
        };
        caption(ui, help);
        if live {
            caption(ui, "Stop live to change devices.");
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Record in another app").clicked() {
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
                self.session = None;
                self.levels = (0.0, 0.0);
                self.message(Ok(String::new()));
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
        ui.add_space(2.0);
        design::meter(ui, "Input level", self.levels.0);
        design::meter(ui, "Output level", self.levels.1);
        if let Some(s) = &self.session {
            caption(ui, &format!("{} Hz in  /  {} Hz out", s.rates.0, s.rates.1));
            let gaps = s.meters.dropouts();
            if gaps > 0 {
                caption(ui, &format!("Audio buffer interruptions: {gaps}"));
            }
        }
    }

    fn voices(&mut self, ui: &mut Ui) {
        design::cover(ui, sound(&self.voice.name), &self.voice.name);
        ui.add_space(12.0);
        self.library(ui);
        ui.add_space(6.0);
    }
}

fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let width = ui.available_width();
    let label_width = (width * 0.32).clamp(76.0, 132.0);
    let readout_width = 58.0;
    ui.horizontal(|ui| {
        let label_response = ui.add_sized(
            [label_width, CONTROL_HEIGHT],
            egui::Label::new(label).halign(Align::Min),
        );
        ui.spacing_mut().slider_width = (width - label_width - readout_width - 3.0 * GAP).max(40.0);
        let slider = ui
            .add(egui::Slider::new(value, range.clone()).show_value(false))
            .labelled_by(label_response.id);
        let number = ui.add_sized(
            [readout_width, CONTROL_HEIGHT],
            egui::DragValue::new(value)
                .range(range)
                .speed(0.01)
                .suffix(suffix)
                .max_decimals(2),
        );
        ui.ctx()
            .accesskit_node_builder(number.id, |n| n.set_label(format!("{label} value")));
        slider.changed() || number.changed()
    })
    .inner
}

fn save_custom(preset: &Preset) -> Result<String, String> {
    validate(preset).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(preset).map_err(|e| e.to_string())?;
    mapping::write_settings(std::path::Path::new(CUSTOM_FILE), json.as_bytes())
        .map_err(|e| format!("Save {CUSTOM_FILE}: {e}"))?;
    Ok(format!("Saved {CUSTOM_FILE}."))
}

fn load_custom() -> Result<Preset, String> {
    let json =
        std::fs::read_to_string(CUSTOM_FILE).map_err(|e| format!("Read {CUSTOM_FILE}: {e}"))?;
    let preset = serde_json::from_str(&json).map_err(|e| format!("Read preset: {e}"))?;
    validate(&preset).map_err(|e| e.to_string())?;
    Ok(preset)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.observe(ui.ctx());
        self.midi.poll();
        if self
            .remote
            .tick(&self.factory, &mut self.voice, self.levels)
        {
            self.collection = Collection::for_preset(&self.voice);
            self.mapping.rearm();
            self.publish();
        }
        if self.mapping.apply(&self.midi.state, &mut self.voice) {
            self.publish();
        }
        ui.ctx()
            .request_repaint_after(if self.midi.selected.is_some() || self.remote.active() {
                METER_INTERVAL
            } else {
                Duration::from_secs(2)
            });
        self.draw(ui);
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
                    caption(ui, "Live voice studio");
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
                                    self.voices(ui);
                                },
                            );
                            ui.allocate_ui_with_layout(
                                vec2(sidebar, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(sidebar);
                                    ui.spacing_mut().item_spacing.x = GAP;
                                    self.routing(ui);
                                },
                            );
                        });
                    } else {
                        design::cover(ui, sound(&self.voice.name), &self.voice.name);
                        self.library(ui);
                        ui.add_space(GAP / 2.0);
                        self.routing(ui);
                    }
                    ui.add_space(GAP / 2.0);
                    let old_port = self.midi.selected.clone();
                    self.keyboard
                        .show(ui, &mut self.midi, self.voice.engine == Engine::Vocal);
                    if self.midi.selected != old_port {
                        self.mapping.rearm();
                    }
                    self.tuning(ui);
                    self.remote.show(ui);
                });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1030.0, 840.0])
            .with_min_inner_size([340.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VoxForge · Live voice studio",
        options,
        Box::new(|cc| {
            design::configure(&cc.egui_ctx);
            Ok(Box::new(App::new()))
        }),
    )
}
