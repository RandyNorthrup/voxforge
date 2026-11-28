#![windows_subsystem = "windows"]

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};
use voxforge_dsp::{Preset, Vocoder};

const ACCENT: egui::Color32 = egui::Color32::from_rgb(34, 211, 238);
const ACCENT2: egui::Color32 = egui::Color32::from_rgb(167, 139, 250);
const LIVE: egui::Color32 = egui::Color32::from_rgb(74, 222, 128);
const KNOB_SIZE: f32 = 64.0;
const KNOB_RADIUS: f32 = 26.0;

struct App {
    preset: Arc<RwLock<Preset>>,
    live: bool,
    status: String,
    level: Arc<AtomicU32>,
    display_level: f32,
    #[allow(dead_code)] // Held open to keep audio streams alive.
    streams: Vec<cpal::Stream>,
}

impl App {
    fn new() -> Self {
        Self {
            preset: Arc::new(RwLock::new(Preset::robot())),
            live: false,
            status: String::from("Ready. Pick a voice, then press Start live."),
            level: Arc::new(AtomicU32::new(0.0_f32.to_bits())),
            display_level: 0.0,
            streams: Vec::new(),
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

// One draggable knob. Drag up/down to change the value.
struct Knob<'a> {
    value: &'a mut f32,
    min: f32,
    max: f32,
    label: &'static str,
}

impl egui::Widget for Knob<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let size = egui::Vec2::splat(KNOB_SIZE + 20.0);
        let mut response = ui.allocate_response(size, egui::Sense::drag());
        let rect = response.rect;
        if response.dragged() {
            let delta = response.drag_delta().y * (self.max - self.min) / 150.0;
            *self.value = (*self.value - delta).clamp(self.min, self.max);
            response.mark_changed();
        }
        let fraction = (*self.value - self.min) / (self.max - self.min);
        let center = rect.center() + egui::Vec2::new(0.0, -10.0);
        let painter = ui.painter().clone();
        painter.circle_filled(
            center,
            KNOB_RADIUS + 4.0,
            egui::Color32::from_rgba_unmultiplied(15, 23, 42, 200),
        );
        painter.circle_stroke(center, KNOB_RADIUS, egui::Stroke::new(3.0, ACCENT));
        let angle = std::f32::consts::TAU * 0.75 * fraction - std::f32::consts::TAU * 0.375;
        let needle = center
            + egui::Vec2::new(
                angle.sin() * KNOB_RADIUS * 0.7,
                -angle.cos() * KNOB_RADIUS * 0.7,
            );
        painter.line_segment(
            [center, needle],
            egui::Stroke::new(4.0, egui::Color32::WHITE),
        );
        painter.circle_filled(center, KNOB_RADIUS * 0.25, ACCENT2);
        let text_y = center.y + KNOB_RADIUS + 10.0;
        painter.text(
            egui::Pos2::new(rect.center().x, text_y),
            egui::Align2::CENTER_TOP,
            format!("{} {:.1}", self.label, *self.value),
            egui::FontId::proportional(12.0),
            egui::Color32::LIGHT_GRAY,
        );
        response
    }
}

fn studio_style() -> egui::Style {
    let mut style = egui::Theme::Dark.default_style();
    style.visuals.selection.bg_fill = ACCENT;
    style.visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    style.spacing.button_padding = egui::vec2(10.0, 8.0);
    style
}

fn toggle_live(app: &mut App) {
    if app.live {
        app.streams.clear();
        app.live = false;
        app.status = String::from("Live stopped.");
    } else {
        match start_live(&app.preset, &app.level) {
            Ok((streams, description)) => {
                app.streams = streams;
                app.live = true;
                app.status = format!("Live running ({description}). Speak into the mic.");
            }
            Err(message) => {
                app.status = format!("Could not start live: {message}");
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.set_style(studio_style());
        let current = f32::from_bits(self.level.load(Ordering::Relaxed));
        self.display_level = current.max(self.display_level * 0.92);
        ui.vertical_centered(|ui| {
            ui.add(
                egui::Image::from_bytes(
                    "bytes://social-preview.png",
                    include_bytes!("../../../assets/social-preview.png") as &[u8],
                )
                .fit_to_exact_size(egui::vec2(440.0, 220.0)),
            );
            ui.add(egui::Label::new(
                egui::RichText::new("VOXFORGE")
                    .size(30.0)
                    .strong()
                    .color(ACCENT),
            ));
            ui.label("Pick a voice — one tap, instant robot voice. Drag a dial to tune it.");
            preset_row(self, ui);
            ui.separator();
            knob_row(self, ui);
            ui.separator();
            io_row(self, ui);
        });
    }
}

fn preset_row(app: &mut App, ui: &mut egui::Ui) {
    egui::Grid::new("presets")
        .num_columns(4)
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for (index, preset) in Preset::all().into_iter().enumerate() {
                let name = preset.name.clone();
                let current = app.preset.read().map_or_default(|guard| guard.name.clone());
                let selected = current == name;
                let button = egui::Button::new(name.clone())
                    .selected(selected)
                    .min_size(egui::vec2(104.0, 42.0));
                if ui.add(button).clicked() {
                    if let Ok(mut guard) = app.preset.write() {
                        *guard = Preset::by_name(&name).unwrap_or_else(Preset::robot);
                    }
                    app.status = format!("Preset: {name}");
                }
                if (index + 1) % 4 == 0 {
                    ui.end_row();
                }
            }
        });
}

fn knob_row(app: &mut App, ui: &mut egui::Ui) {
    let Ok(mut guard) = app.preset.write() else {
        app.status = String::from("Preset lock poisoned; restart to reset.");
        return;
    };
    egui::Grid::new("knobs")
        .num_columns(4)
        .spacing([4.0, 4.0])
        .show(ui, |ui| {
            ui.add(Knob {
                value: &mut guard.pitch,
                min: -12.0,
                max: 12.0,
                label: "Pitch",
            });
            ui.add(Knob {
                value: &mut guard.formant,
                min: 0.5,
                max: 2.0,
                label: "Formant",
            });
            ui.add(Knob {
                value: &mut guard.distortion,
                min: 0.0,
                max: 1.0,
                label: "Distortion",
            });
            ui.add(Knob {
                value: &mut guard.chorus,
                min: 0.0,
                max: 1.0,
                label: "Chorus",
            });
            ui.end_row();
            ui.add(Knob {
                value: &mut guard.dry_mix,
                min: 0.0,
                max: 1.0,
                label: "Dry mix",
            });
            ui.add(Knob {
                value: &mut guard.output_gain,
                min: 0.0,
                max: 2.0,
                label: "Output",
            });
            ui.add(Knob {
                value: &mut guard.band_gain,
                min: 0.0,
                max: 2.0,
                label: "Band gain",
            });
            ui.add(Knob {
                value: &mut guard.carrier_gain,
                min: 0.0,
                max: 2.0,
                label: "Carrier",
            });
        });
}

fn io_row(app: &mut App, ui: &mut egui::Ui) {
    ui.label("Save writes custom.json in the app folder.");
    ui.horizontal(|ui| {
        if ui.button("Save custom").clicked() {
            match save_custom(&app.preset) {
                Ok(()) => app.status = String::from("Saved custom.json."),
                Err(message) => app.status = format!("Save failed: {message}"),
            }
        }
        if ui.button("Load custom").clicked() {
            match load_custom(&app.preset) {
                Ok(()) => app.status = String::from("Loaded custom.json."),
                Err(message) => app.status = format!("Load failed: {message}"),
            }
        }
    });
    let meter_response = ui.allocate_response(egui::vec2(300.0, 18.0), egui::Sense::hover());
    let meter_rect = meter_response.rect;
    let painter = ui.painter().clone();
    painter.rect_filled(
        meter_rect,
        4.0,
        egui::Color32::from_rgba_unmultiplied(15, 23, 42, 200),
    );
    let fill = meter_rect.width() * app.display_level.clamp(0.0, 1.0);
    painter.rect_filled(
        egui::Rect::from_min_size(meter_rect.min, egui::vec2(fill, meter_rect.height())),
        4.0,
        if app.live { LIVE } else { ACCENT },
    );
    ui.label("Input");
    let label = if app.live { "Stop live" } else { "Start live" };
    let button = egui::Button::new(label).min_size(egui::vec2(220.0, 52.0));
    if ui.add(button).clicked() {
        toggle_live(app);
    }
    if app.live {
        ui.colored_label(LIVE, "\u{25CF} LIVE");
    }
    ui.label(&app.status);
}

fn save_custom(shared: &Arc<RwLock<Preset>>) -> Result<(), String> {
    let preset = shared
        .read()
        .map_err(|_| String::from("preset lock poisoned"))?
        .clone();
    voxforge_dsp::validate(&preset).map_err(|error| error.to_string())?;
    let json = serde_json::to_string_pretty(&preset).map_err(|error| error.to_string())?;
    std::fs::write("custom.json", json).map_err(|error| error.to_string())
}

fn load_custom(shared: &Arc<RwLock<Preset>>) -> Result<(), String> {
    let text = std::fs::read_to_string("custom.json")
        .map_err(|error| format!("read custom.json: {error}"))?;
    let preset: Preset =
        serde_json::from_str(&text).map_err(|error| format!("parse custom.json: {error}"))?;
    voxforge_dsp::validate(&preset).map_err(|error| error.to_string())?;
    *shared
        .write()
        .map_err(|_| String::from("preset lock poisoned"))? = preset;
    Ok(())
}

fn start_live(
    shared: &Arc<RwLock<Preset>>,
    level: &Arc<AtomicU32>,
) -> Result<(Vec<cpal::Stream>, String), String> {
    let host = cpal::default_host();
    let input = host
        .default_input_device()
        .ok_or_else(|| String::from("no input device found"))?;
    let output = host
        .default_output_device()
        .ok_or_else(|| String::from("no output device found"))?;
    let input_name = input.to_string();
    let output_name = output.to_string();
    let input_config = input
        .default_input_config()
        .map_err(|error| format!("input config: {error}"))?;
    let output_config = output
        .default_output_config()
        .map_err(|error| format!("output config: {error}"))?;
    let input_channels = usize::from(input_config.channels());
    let output_channels = usize::from(output_config.channels());
    #[allow(clippy::cast_precision_loss)] // Audio rates are exact in f32.
    let sample_rate = output_config.sample_rate() as f32;
    let bands = shared.read().map_or(12, |guard| guard.bands);
    let mut vocoder = Vocoder::new(bands.max(2));
    let mut pending: Vec<f32> = Vec::new();
    let shared_output = shared.clone();
    let level_input = level.clone();
    let error_handler = |error| eprintln!("stream error: {error}");
    let (sender, receiver) = std::sync::mpsc::channel::<Vec<f32>>();
    let input_stream = input
        .build_input_stream(
            cpal::StreamConfig::from(input_config),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let mono: Vec<f32> = data
                    .chunks_exact(input_channels)
                    .map(|chunk| chunk[0])
                    .collect();
                let peak = mono
                    .iter()
                    .fold(0.0_f32, |acc, &sample| acc.max(sample.abs()));
                level_input.store(peak.to_bits(), Ordering::Relaxed);
                let _ = sender.send(mono);
            },
            error_handler,
            None,
        )
        .map_err(|error| format!("open input: {error}"))?;
    let output_stream = output
        .build_output_stream(
            cpal::StreamConfig::from(output_config),
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                while let Ok(chunk) = receiver.try_recv() {
                    pending.extend_from_slice(&chunk);
                }
                let preset_clone = shared_output.read().ok().map(|guard| (*guard).clone());
                let preset_owned = preset_clone.unwrap_or_else(Preset::robot);
                let frames = data.len() / output_channels.max(1);
                let usable = pending.len().min(frames);
                let mut processed = vec![0.0; usable];
                if usable > 0 {
                    vocoder.process_block(
                        &pending[..usable],
                        &mut processed,
                        &preset_owned,
                        sample_rate,
                    );
                    pending.drain(..usable);
                }
                for (offset, chunk) in data.chunks_exact_mut(output_channels).enumerate() {
                    let value = if offset < processed.len() {
                        processed[offset]
                    } else {
                        0.0
                    };
                    for channel_sample in chunk.iter_mut() {
                        *channel_sample = value;
                    }
                }
            },
            error_handler,
            None,
        )
        .map_err(|error| format!("open output: {error}"))?;
    input_stream
        .play()
        .map_err(|error| format!("play input: {error}"))?;
    output_stream
        .play()
        .map_err(|error| format!("play output: {error}"))?;
    Ok((
        vec![input_stream, output_stream],
        format!("{input_name} -> {output_name}"),
    ))
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([540.0, 840.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VoxForge 0.1.0 beta",
        options,
        Box::new(|_cc| Ok(Box::<App>::new(App::new()))),
    )
}
