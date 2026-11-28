use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, RwLock};
use voxforge_dsp::{Preset, Vocoder};

struct App {
    preset: Arc<RwLock<Preset>>,
    live: bool,
    status: String,
    #[allow(dead_code)] // Held open to keep audio streams alive.
    streams: Vec<cpal::Stream>,
}

impl App {
    fn new() -> Self {
        Self {
            preset: Arc::new(RwLock::new(Preset::robot())),
            live: false,
            status: String::from("Ready. Pick a preset, then press Start live."),
            streams: Vec::new(),
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("VoxForge 0.1.0 beta");
            ui.label("Pick a preset, tune it, hear it live.");
            ui.horizontal_wrapped(|ui| {
                for preset in Preset::all() {
                    let name = preset.name.clone();
                    let current = self
                        .preset
                        .read()
                        .map_or_default(|guard| guard.name.clone());
                    let selected = current == name;
                    if ui.selectable_label(selected, name.clone()).clicked() {
                        if let Ok(mut guard) = self.preset.write() {
                            *guard = Preset::by_name(&name).unwrap_or_else(Preset::robot);
                        }
                        self.status = format!("Preset: {name}");
                    }
                }
            });
            ui.separator();
            let Ok(mut guard) = self.preset.write() else {
                self.status = String::from("Preset lock poisoned; restart to reset.");
                return;
            };
            ui.add(egui::Slider::new(&mut guard.pitch, -12.0..=12.0).text("Pitch (semitones)"));
            ui.add(egui::Slider::new(&mut guard.formant, 0.5..=2.0).text("Formant"));
            ui.add(egui::Slider::new(&mut guard.distortion, 0.0..=1.0).text("Distortion"));
            ui.add(egui::Slider::new(&mut guard.chorus, 0.0..=1.0).text("Chorus"));
            ui.add(egui::Slider::new(&mut guard.dry_mix, 0.0..=1.0).text("Dry mix"));
            ui.add(egui::Slider::new(&mut guard.output_gain, 0.0..=2.0).text("Output gain"));
            ui.add(egui::Slider::new(&mut guard.bands, 2..=24).text("Bands"));
            ui.add(egui::Slider::new(&mut guard.band_gain, 0.0..=2.0).text("Band gain"));
            ui.add(egui::Slider::new(&mut guard.carrier_gain, 0.0..=2.0).text("Carrier gain"));
            drop(guard);
            ui.separator();
            ui.label("Save writes custom.json in the app folder.");
            ui.horizontal(|ui| {
                if ui.button("Save custom").clicked() {
                    match save_custom(&self.preset) {
                        Ok(()) => self.status = String::from("Saved custom.json."),
                        Err(message) => self.status = format!("Save failed: {message}"),
                    }
                }
                if ui.button("Load custom").clicked() {
                    match load_custom(&self.preset) {
                        Ok(()) => self.status = String::from("Loaded custom.json."),
                        Err(message) => self.status = format!("Load failed: {message}"),
                    }
                }
            });
            ui.separator();
            let label = if self.live { "Stop live" } else { "Start live" };
            if ui.button(label).clicked() {
                if self.live {
                    self.streams.clear();
                    self.live = false;
                    self.status = String::from("Live stopped.");
                } else {
                    match start_live(&self.preset) {
                        Ok((streams, description)) => {
                            self.streams = streams;
                            self.live = true;
                            self.status =
                                format!("Live running ({description}). Speak into the mic.");
                        }
                        Err(message) => {
                            self.status = format!("Could not start live: {message}");
                        }
                    }
                }
            }
            ui.label(&self.status);
        });
    }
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

fn start_live(shared: &Arc<RwLock<Preset>>) -> Result<(Vec<cpal::Stream>, String), String> {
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
        viewport: egui::ViewportBuilder::default().with_inner_size([480.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "VoxForge 0.1.0 beta",
        options,
        Box::new(|_cc| Ok(Box::<App>::new(App::new()))),
    )
}
