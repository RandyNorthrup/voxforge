use clap::Parser;
use std::path::PathBuf;
use voxforge_dsp::{validate, Preset, Vocoder};

/// `VoxForge` CLI: apply a voice preset to a WAV file.
#[derive(Parser, Debug)]
#[command(name = "voxforge-cli", version, about)]
struct Cli {
    /// Built-in preset name (robot, alien, monster, batman, cowboy,
    /// deep-monster, clean, singing). Required unless --list-presets.
    #[arg(long)]
    preset: Option<String>,
    /// Path to a JSON preset file. Overrides --preset when set.
    #[arg(long)]
    preset_file: Option<PathBuf>,
    /// Input WAV file. Required unless --list-presets.
    #[arg(long)]
    input: Option<PathBuf>,
    /// Output WAV file. Required unless --list-presets.
    #[arg(long)]
    output: Option<PathBuf>,
    /// List built-in presets and exit.
    #[arg(long)]
    list_presets: bool,
}

fn main() {
    let cli = Cli::parse();
    if cli.list_presets {
        for preset in Preset::all() {
            println!("{}", preset.name);
        }
        return;
    }
    let preset = match load_preset(&cli) {
        Ok(preset) => preset,
        Err(message) => {
            eprintln!("error: {message}");
            std::process::exit(1);
        }
    };
    if let Err(message) = validate(&preset).map_err(|error| error.to_string()) {
        eprintln!("error: invalid preset `{}`: {message}", preset.name);
        std::process::exit(1);
    }
    let (Some(input_path), Some(output_path)) = (cli.input, cli.output) else {
        eprintln!("error: --input and --output are required");
        std::process::exit(1);
    };
    match process_file(&input_path, &output_path, &preset) {
        Ok(()) => println!("wrote {}", output_path.display()),
        Err(message) => {
            eprintln!("error: {message}");
            std::process::exit(1);
        }
    }
}

fn load_preset(cli: &Cli) -> Result<Preset, String> {
    if let Some(path) = &cli.preset_file {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("read preset {}: {error}", path.display()))?;
        let preset: Preset =
            serde_json::from_str(&text).map_err(|error| format!("parse preset: {error}"))?;
        return Ok(preset);
    }
    let Some(name) = &cli.preset else {
        return Err(String::from(
            "missing --preset or --preset-file (or use --list-presets)",
        ));
    };
    Preset::by_name(name).ok_or_else(|| format!("unknown preset: {name}"))
}

fn process_file(
    input_path: &PathBuf,
    output_path: &PathBuf,
    preset: &Preset,
) -> Result<(), String> {
    let mut reader = hound::WavReader::open(input_path)
        .map_err(|error| format!("open input {}: {error}", input_path.display()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|sample| sample.map(|value| f32::from(value) / f32::from(i16::MAX)))
        .collect::<Result<Vec<f32>, _>>()
        .map_err(|error| format!("read samples: {error}"))?;
    #[allow(clippy::cast_precision_loss)] // Sample rates are well under 2^24, exact in f32.
    let sample_rate = spec.sample_rate as f32;
    let mut vocoder = Vocoder::new(preset.bands);
    let mut output = vec![0.0; samples.len()];
    vocoder.process_block(&samples, &mut output, preset, sample_rate);
    let mut writer = hound::WavWriter::create(output_path, spec)
        .map_err(|error| format!("create output: {error}"))?;
    for sample in output {
        let clamped = sample.clamp(-1.0, 1.0);
        #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
        // Clamped to full scale before cast.
        let value = (clamped * f32::from(i16::MAX)) as i16;
        writer
            .write_sample(value)
            .map_err(|error| format!("write sample: {error}"))?;
    }
    writer
        .finalize()
        .map_err(|error| format!("finalize output: {error}"))?;
    Ok(())
}
