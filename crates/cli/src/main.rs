use clap::Parser;
use std::path::PathBuf;
use voxforge_dsp::{validate, Preset, Vocoder};

/// `VoxForge` CLI: apply a voice preset to a WAV file.
#[derive(Parser, Debug)]
#[command(name = "voxforge-cli", version, about)]
struct Cli {
    /// Built-in preset name. Use --list-presets to see every sound.
    #[arg(long)]
    preset: Option<String>,
    /// Path to a JSON preset file. Use in place of --preset.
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
    if cli.preset.is_some() && cli.preset_file.is_some() {
        return Err(String::from(
            "--preset and --preset-file cannot be combined",
        ));
    }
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
    let channels = usize::from(spec.channels);
    if channels == 0 || channels > 2 {
        return Err(format!(
            "unsupported channel count {channels} (mono or stereo only)"
        ));
    }
    if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
        return Err(String::from("Input WAV must be 16-bit PCM."));
    }
    if !(8_000..=768_000).contains(&spec.sample_rate) {
        return Err(String::from(
            "Input WAV sample rate must be between 8 and 768 kHz.",
        ));
    }
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|sample| sample.map(|value| f32::from(value) / f32::from(i16::MAX)))
        .collect::<Result<Vec<f32>, _>>()
        .map_err(|error| format!("read samples: {error}"))?;
    if !samples.len().is_multiple_of(channels) {
        return Err(String::from("truncated sample data in input WAV"));
    }
    #[allow(clippy::cast_precision_loss)] // Sample rates are well under 2^24, exact in f32.
    let sample_rate = spec.sample_rate as f32;
    let mut output = vec![0.0; samples.len()];
    if channels == 1 {
        render_channel(&samples, &mut output, preset, sample_rate);
    } else {
        // Stereo: process each channel with its own state, then re-interleave.
        let frames = samples.len() / 2;
        let mut left = vec![0.0; frames];
        let mut right = vec![0.0; frames];
        let mut left_out = vec![0.0; frames];
        let mut right_out = vec![0.0; frames];
        for index in 0..frames {
            left[index] = samples[index * 2];
            right[index] = samples[index * 2 + 1];
        }
        render_channel(&left, &mut left_out, preset, sample_rate);
        render_channel(&right, &mut right_out, preset, sample_rate);
        for index in 0..frames {
            output[index * 2] = left_out[index];
            output[index * 2 + 1] = right_out[index];
        }
    }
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

// Flush the causal window so WAVs retain both the first articulation and
// the final samples on the original timeline.
fn render_channel(input: &[f32], output: &mut [f32], preset: &Preset, rate: f32) {
    let mut v = Vocoder::at_rate(preset.bands, rate);
    v.process_block(input, output, preset, rate);
    let delay = Vocoder::latency_frames(preset, rate);
    if delay == 0 || output.is_empty() {
        return;
    }
    let mut tail = vec![0.0; delay];
    v.process_block(&vec![0.0; delay], &mut tail, preset, rate);
    let written = output.len().saturating_sub(delay);
    let start = delay.saturating_sub(output.len());
    if written > 0 {
        output.copy_within(delay.., 0);
    }
    output[written..].copy_from_slice(&tail[start..]);
}

#[cfg(test)]
mod tests {
    use super::{load_preset, process_file, Cli};
    use std::path::PathBuf;
    use voxforge_dsp::Preset;

    fn test_paths() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir();
        let stamp = std::process::id();
        (
            dir.join(format!("voxforge-test-in-{stamp}.wav")),
            dir.join(format!("voxforge-test-out-{stamp}.wav")),
        )
    }

    fn write_sine(path: &PathBuf, frames: u32) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).expect("create test wav");
        for index in 0..frames {
            #[allow(clippy::cast_precision_loss)] // Test frame count is small.
            let phase = std::f32::consts::TAU * 440.0 * index as f32 / 48000.0;
            #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
            let sample = (phase.sin() * 0.5 * f32::from(i16::MAX)) as i16;
            writer.write_sample(sample).expect("write test sample");
        }
        writer.finalize().expect("finalize test wav");
    }

    #[test]
    fn wav_compensation_preserves_first_and_last_samples_on_short_and_long_clips() {
        let preset = Preset {
            dry_mix: 1.0,
            ..Preset::neutral()
        };
        for size in [1, 17, 1024, 4800] {
            let mut dry = vec![0.0; size];
            dry[0] = 0.25;
            dry[size - 1] = -0.5;
            let mut wet = vec![0.0; size];
            super::render_channel(&dry, &mut wet, &preset, 48_000.0);
            assert!(
                dry.iter().zip(wet).all(|(a, b)| (a - b).abs() < 1e-6),
                "WAV timeline shifted at {size} frames"
            );
        }
    }

    #[test]
    fn rejects_missing_preset() {
        let cli = Cli {
            preset: None,
            preset_file: None,
            input: None,
            output: None,
            list_presets: false,
        };
        let error = load_preset(&cli).expect_err("missing preset must fail");
        assert!(error.contains("missing"));
    }

    #[test]
    fn rejects_unknown_preset_name() {
        let cli = Cli {
            preset: Some(String::from("nope")),
            preset_file: None,
            input: None,
            output: None,
            list_presets: false,
        };
        let error = load_preset(&cli).expect_err("unknown preset must fail");
        assert!(error.contains("unknown preset"));
    }

    #[test]
    fn rejects_combined_preset_flags() {
        let cli = Cli {
            preset: Some(String::from("robot")),
            preset_file: Some(PathBuf::from("presets/robot.json")),
            input: None,
            output: None,
            list_presets: false,
        };
        let error = load_preset(&cli).expect_err("combined flags must fail");
        assert!(error.contains("cannot be combined"));
    }

    #[test]
    fn wav_round_trip_preserves_frame_count() {
        let (input, output) = test_paths();
        write_sine(&input, 4800);
        let preset = Preset::alien();
        process_file(&input, &output, &preset).expect("process test wav");
        let reader = hound::WavReader::open(&output).expect("open test output");
        assert_eq!(reader.duration(), 4800);
        assert_eq!(reader.spec().sample_rate, 48000);
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&output);
    }
}
