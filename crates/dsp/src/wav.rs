//! WAV file conversion shared by the command line and the studio.
use crate::dsp::{Input, PlayedKeys};
use crate::preset::Preset;
use crate::render::render;
use std::path::Path;

const MIN_RATE: u32 = 8_000;
const MAX_RATE: u32 = 768_000;

/// Largest magnitude of a signed sample with the given bit depth.
fn full_scale(bits: u16) -> f32 {
    f32::from(bits - 1).exp2()
}

/// Read a mono or stereo WAV as one mono channel in the range -1 to 1.
///
/// # Errors
/// Returns a message naming the file and what is unsupported about it.
pub fn read(path: &Path) -> Result<(Vec<f32>, hound::WavSpec), String> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|error| format!("open input {}: {error}", path.display()))?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels);
    if channels == 0 || channels > 2 {
        return Err(format!(
            "unsupported channel count {channels} (mono or stereo only)"
        ));
    }
    if !(MIN_RATE..=MAX_RATE).contains(&spec.sample_rate) {
        return Err(String::from(
            "Input WAV sample rate must be between 8 and 768 kHz.",
        ));
    }
    let failed = |error: hound::Error| format!("read samples: {error}");
    let samples: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(failed)?,
        (hound::SampleFormat::Int, bits @ (8 | 16 | 24 | 32)) => {
            let scale = full_scale(bits);
            reader
                .samples::<i32>()
                .map(|sample| {
                    #[allow(clippy::cast_precision_loss)]
                    // 24 bits are exact. 32-bit rounding is below the noise floor.
                    sample.map(|value| value as f32 / scale)
                })
                .collect::<Result<_, _>>()
                .map_err(failed)?
        }
        (format, bits) => {
            return Err(format!(
            "unsupported WAV format: {bits}-bit {format:?}. Use 8 to 32-bit PCM or 32-bit float."
        ))
        }
    };
    if !samples.len().is_multiple_of(channels) {
        return Err(String::from("truncated sample data in input WAV"));
    }
    // A voice is one source. Stereo recordings are summed before processing.
    let mono = samples
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / f32::from(spec.channels))
        .collect();
    Ok((mono, spec))
}

/// Write mono frames to every channel of a WAV in the given format.
///
/// # Errors
/// Returns a message naming the file when it cannot be written.
pub fn write(path: &Path, spec: hound::WavSpec, frames: &[f32]) -> Result<(), String> {
    let failed = |error: hound::Error| format!("write {}: {error}", path.display());
    let mut writer = hound::WavWriter::create(path, spec).map_err(failed)?;
    let scale = full_scale(spec.bits_per_sample);
    for &frame in frames {
        let sample = frame.clamp(-1.0, 1.0);
        for _ in 0..spec.channels {
            if spec.sample_format == hound::SampleFormat::Float {
                writer.write_sample(sample).map_err(failed)?;
            } else {
                #[allow(clippy::cast_possible_truncation)]
                // Clamped to one step inside full scale before the cast.
                let value = (sample * (scale - 1.0)).round() as i32;
                writer.write_sample(value).map_err(failed)?;
            }
        }
    }
    writer.finalize().map_err(failed)
}

/// Change the voice in a WAV file. The output keeps the input's format,
/// length and channel count, with the voice centered on both channels.
///
/// # Errors
/// Returns a message when either file cannot be used.
pub fn convert(
    input_path: &Path,
    output_path: &Path,
    preset: &Preset,
    input: Input,
    keys: PlayedKeys,
) -> Result<(), String> {
    let (mono, spec) = read(input_path)?;
    #[allow(clippy::cast_precision_loss)] // Sample rates are well under 2^24, exact in f32.
    let rate = spec.sample_rate as f32;
    let output = render(&mono, preset, rate, input, keys);
    write(output_path, spec, &output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("voxforge-wav-{}-{name}", std::process::id()))
    }

    fn write_tone(path: &Path, spec: hound::WavSpec, frames: u16) {
        let mut writer = hound::WavWriter::create(path, spec).expect("create test wav");
        for index in 0..frames {
            let phase = std::f32::consts::TAU * 220.0 * f32::from(index) / 48_000.0;
            for channel in 0..spec.channels {
                // Only the left channel carries signal, to prove both are read.
                let sample = if channel == 0 { phase.sin() * 0.5 } else { 0.0 };
                if spec.sample_format == hound::SampleFormat::Float {
                    writer.write_sample(sample).expect("write");
                } else {
                    #[allow(clippy::cast_possible_truncation)] // Inside full scale.
                    let value = (sample * (full_scale(spec.bits_per_sample) - 1.0)) as i32;
                    writer.write_sample(value).expect("write");
                }
            }
        }
        writer.finalize().expect("finalize test wav");
    }

    #[test]
    fn every_supported_format_round_trips_with_its_length_and_format() {
        let formats = [
            (8, hound::SampleFormat::Int),
            (16, hound::SampleFormat::Int),
            (24, hound::SampleFormat::Int),
            (32, hound::SampleFormat::Int),
            (32, hound::SampleFormat::Float),
        ];
        let preset = Preset::by_name("deeper-voice").expect("factory voice");
        for (bits, sample_format) in formats {
            for channels in [1, 2] {
                let spec = hound::WavSpec {
                    channels,
                    sample_rate: 48_000,
                    bits_per_sample: bits,
                    sample_format,
                };
                let input = temp(&format!("in-{bits}-{channels}-{sample_format:?}.wav"));
                let output = temp(&format!("out-{bits}-{channels}-{sample_format:?}.wav"));
                write_tone(&input, spec, 9600);
                convert(
                    &input,
                    &output,
                    &preset,
                    Input::default(),
                    PlayedKeys::default(),
                )
                .expect("convert test wav");
                let reader = hound::WavReader::open(&output).expect("open test output");
                assert_eq!(reader.duration(), 9600);
                assert_eq!(reader.spec(), spec);
                let (samples, _) = read(&output).expect("read output");
                let peak = samples.iter().fold(0.0_f32, |a, x| a.max(x.abs()));
                assert!(
                    peak > 0.05,
                    "{bits}-bit {channels}-channel output is silent"
                );
                let _ = std::fs::remove_file(&input);
                let _ = std::fs::remove_file(&output);
            }
        }
    }

    #[test]
    fn stereo_output_carries_the_voice_on_both_channels() {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let (input, output) = (temp("stereo-in.wav"), temp("stereo-out.wav"));
        write_tone(&input, spec, 4800);
        let preset = Preset::by_name("clean").expect("factory voice");
        convert(
            &input,
            &output,
            &preset,
            Input::default(),
            PlayedKeys::default(),
        )
        .expect("convert");
        let samples: Vec<i16> = hound::WavReader::open(&output)
            .expect("open")
            .samples::<i16>()
            .collect::<Result<_, _>>()
            .expect("samples");
        assert!(samples
            .as_chunks::<2>()
            .0
            .iter()
            .all(|frame| frame[0] == frame[1]));
        assert!(samples.iter().any(|&s| s.abs() > 1000));
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&output);
    }

    #[test]
    fn missing_and_unsupported_files_fail_with_a_clear_message() {
        let preset = Preset::by_name("clean").expect("factory voice");
        let error = convert(
            &temp("missing.wav"),
            &temp("unused.wav"),
            &preset,
            Input::default(),
            PlayedKeys::default(),
        )
        .expect_err("missing input must fail");
        assert!(error.contains("open input"), "{error}");
        let not_wav = temp("text.wav");
        std::fs::write(&not_wav, "plain text").expect("write");
        assert!(read(&not_wav).is_err());
        let _ = std::fs::remove_file(&not_wav);
    }
}
