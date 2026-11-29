use clap::Parser;
use std::path::PathBuf;
use voxforge_dsp::{validate, wav, Input, Param, PlayedKeys, Preset, POLYPHONY};

const DB_PER_DECADE: f32 = 20.0;
const NOTE_VELOCITY: u8 = 100;
const MAX_NOTE: u8 = 127;

/// `VoxForge` CLI: change the voice in a WAV file.
#[derive(Parser, Debug)]
#[command(name = "voxforge-cli", version, about)]
struct Cli {
    /// Built-in voice name. Use --list-presets to see every voice.
    #[arg(long)]
    preset: Option<String>,
    /// Path to a voice JSON file. Use in place of --preset.
    #[arg(long)]
    preset_file: Option<PathBuf>,
    /// Input WAV file: mono or stereo, 8 to 32-bit PCM or 32-bit float.
    #[arg(long)]
    input: Option<PathBuf>,
    /// Output WAV file, written in the input's format.
    #[arg(long)]
    output: Option<PathBuf>,
    /// List built-in voice names and exit.
    #[arg(long)]
    list_presets: bool,
    /// With --list-presets, also print each voice's section and description.
    #[arg(long, requires = "list_presets")]
    details: bool,
    /// Override a voice control, e.g. --set pitch=-3 --set reverb=0.2.
    /// Use --list-controls to see every control and its range.
    #[arg(long = "set", value_name = "CONTROL=VALUE")]
    overrides: Vec<String>,
    /// List the voice controls accepted by --set and exit.
    #[arg(long)]
    list_controls: bool,
    /// Hold MIDI notes so the voice sings them, e.g. --notes 57,64.
    #[arg(long, value_delimiter = ',', value_name = "NOTE")]
    notes: Vec<u8>,
    /// Gain applied to the recording before processing, in dB.
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    input_gain: f32,
    /// Mute the recording below this level in dBFS, e.g. --gate -45.
    #[arg(long, allow_negative_numbers = true)]
    gate: Option<f32>,
}

fn main() {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(Some(message)) => println!("{message}"),
        Ok(None) => {}
        Err(message) => {
            eprintln!("error: {message}");
            std::process::exit(1);
        }
    }
}

fn run(cli: &Cli) -> Result<Option<String>, String> {
    if cli.list_presets {
        for preset in Preset::all() {
            if cli.details {
                println!(
                    "{:<18} {:<17} {} — {}",
                    preset.name,
                    preset.category.label(),
                    preset.display_title(),
                    preset.description
                );
            } else {
                println!("{}", preset.name);
            }
        }
        return Ok(None);
    }
    if cli.list_controls {
        for param in Param::ALL {
            let spec = param.spec();
            println!(
                "{:<14} {:<17} {} to {}{}",
                spec.id, spec.label, spec.min, spec.max, spec.unit
            );
        }
        return Ok(None);
    }
    let preset = load_preset(cli)?;
    let keys = held_notes(&cli.notes)?;
    let input = input_settings(cli)?;
    let (Some(input_path), Some(output_path)) = (&cli.input, &cli.output) else {
        return Err(String::from("--input and --output are required"));
    };
    wav::convert(input_path, output_path, &preset, input, keys)?;
    Ok(Some(format!("wrote {}", output_path.display())))
}

fn load_preset(cli: &Cli) -> Result<Preset, String> {
    if cli.preset.is_some() && cli.preset_file.is_some() {
        return Err(String::from(
            "--preset and --preset-file cannot be combined",
        ));
    }
    let mut preset = if let Some(path) = &cli.preset_file {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("read preset {}: {error}", path.display()))?;
        serde_json::from_str(&text).map_err(|error| format!("parse preset: {error}"))?
    } else {
        let Some(name) = &cli.preset else {
            return Err(String::from(
                "missing --preset or --preset-file (or use --list-presets)",
            ));
        };
        Preset::by_name(name).ok_or_else(|| format!("unknown preset: {name}"))?
    };
    for item in &cli.overrides {
        let (id, text) = item
            .split_once('=')
            .ok_or_else(|| format!("--set {item}: use CONTROL=VALUE"))?;
        let param = Param::from_id(id.trim())
            .ok_or_else(|| format!("--set {item}: unknown control (see --list-controls)"))?;
        let value: f32 = text
            .trim()
            .parse()
            .map_err(|_| format!("--set {item}: value is not a number"))?;
        let spec = param.spec();
        if !(spec.min..=spec.max).contains(&value) {
            return Err(format!(
                "--set {item}: {} takes {} to {}",
                spec.id, spec.min, spec.max
            ));
        }
        param.set(&mut preset, value);
    }
    validate(&preset).map_err(|error| format!("invalid preset `{}`: {error}", preset.name))?;
    Ok(preset)
}

fn held_notes(notes: &[u8]) -> Result<PlayedKeys, String> {
    if notes.len() > POLYPHONY {
        return Err(format!("--notes takes at most {POLYPHONY} notes"));
    }
    let mut keys = PlayedKeys::default();
    for (slot, &note) in keys.notes.iter_mut().zip(notes) {
        if note > MAX_NOTE {
            return Err(format!(
                "--notes {note}: MIDI notes run from 0 to {MAX_NOTE}"
            ));
        }
        *slot = (note, NOTE_VELOCITY);
    }
    Ok(keys)
}

fn input_settings(cli: &Cli) -> Result<Input, String> {
    if !(-60.0..=24.0).contains(&cli.input_gain) {
        return Err(String::from("--input-gain takes -60 to 24 dB"));
    }
    let gate = match cli.gate {
        None => 0.0,
        Some(db) if (-90.0..=0.0).contains(&db) => 10.0_f32.powf(db / DB_PER_DECADE),
        Some(_) => return Err(String::from("--gate takes -90 to 0 dBFS")),
    };
    Ok(Input {
        gain: 10.0_f32.powf(cli.input_gain / DB_PER_DECADE),
        gate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cli(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("voxforge-cli").chain(args.iter().copied()))
            .expect("arguments parse")
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("voxforge-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_file_is_converted_end_to_end() {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let (input, output) = (temp("in.wav"), temp("out.wav"));
        let mut writer = hound::WavWriter::create(&input, spec).expect("create");
        for index in 0..4800_u16 {
            let phase = std::f32::consts::TAU * 220.0 * f32::from(index) / 48_000.0;
            #[allow(clippy::cast_possible_truncation)] // Half of 16-bit full scale.
            writer
                .write_sample((phase.sin() * 16_000.0) as i16)
                .expect("write");
        }
        writer.finalize().expect("finalize");
        let message = run(&cli(&[
            "--preset",
            "alien",
            "--input",
            input.to_str().expect("utf-8 path"),
            "--output",
            output.to_str().expect("utf-8 path"),
        ]))
        .expect("conversion succeeds")
        .expect("a completion message");
        assert!(message.starts_with("wrote "));
        let reader = hound::WavReader::open(&output).expect("open output");
        assert_eq!(reader.duration(), 4800);
        assert_eq!(reader.spec(), spec);
        let error = run(&cli(&["--preset", "alien"])).expect_err("paths are required");
        assert!(error.contains("--input and --output"));
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn rejects_missing_unknown_and_combined_presets() {
        let error = load_preset(&cli(&[])).expect_err("missing preset must fail");
        assert!(error.contains("missing"));
        let error = load_preset(&cli(&["--preset", "nope"])).expect_err("unknown must fail");
        assert!(error.contains("unknown preset"));
        let error = load_preset(&cli(&[
            "--preset",
            "robot",
            "--preset-file",
            "presets/robot.json",
        ]))
        .expect_err("combined flags must fail");
        assert!(error.contains("cannot be combined"));
    }

    #[test]
    fn overrides_apply_inside_their_range_and_fail_loudly_outside_it() {
        let preset = load_preset(&cli(&[
            "--preset",
            "batman",
            "--set",
            "pitch=-7",
            "--set",
            "reverb=0.5",
        ]))
        .expect("valid overrides");
        assert_eq!(preset.pitch.to_bits(), (-7.0_f32).to_bits());
        assert_eq!(preset.reverb.to_bits(), 0.5_f32.to_bits());
        for bad in ["pitch=99", "nope=1", "pitch", "pitch=low"] {
            let error = load_preset(&cli(&["--preset", "batman", "--set", bad]))
                .expect_err("bad override must fail");
            assert!(error.contains(bad), "{error}");
        }
    }

    #[test]
    fn out_of_range_preset_files_are_rejected_not_defaulted() {
        let path = temp("bad.json");
        std::fs::write(&path, r#"{"name":"bad","pitch":40}"#).expect("write preset");
        let error = load_preset(&cli(&["--preset-file", path.to_str().expect("utf-8 path")]))
            .expect_err("out-of-range file must fail");
        assert!(error.contains("pitch"), "{error}");
        std::fs::write(&path, "{ not json").expect("write preset");
        let error = load_preset(&cli(&["--preset-file", path.to_str().expect("utf-8 path")]))
            .expect_err("malformed file must fail");
        assert!(error.contains("parse preset"), "{error}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn gate_gain_and_note_arguments_are_validated() {
        let settings =
            input_settings(&cli(&["--gate", "-40", "--input-gain", "6"])).expect("valid");
        assert!((settings.gate - 0.01).abs() < 1e-6);
        assert!((settings.gain - 1.995_262_3).abs() < 1e-4);
        assert!(input_settings(&cli(&["--gate", "3"])).is_err());
        assert!(input_settings(&cli(&["--input-gain", "90"])).is_err());
        assert_eq!(
            held_notes(&[57, 64]).expect("notes").notes[1],
            (64, NOTE_VELOCITY)
        );
        assert!(held_notes(&[200]).is_err());
        assert!(held_notes(&[60; 9]).is_err());
    }
}
