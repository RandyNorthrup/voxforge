use std::fmt;

use crate::preset::Preset;

/// DSP errors. Invalid presets are rejected loudly; nothing silently
/// falls back to a default.
#[derive(Debug, Clone, PartialEq)]
pub enum DspError {
    UnknownPreset {
        name: String,
    },
    InvalidField {
        field: &'static str,
        message: String,
    },
}

impl fmt::Display for DspError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPreset { name } => write!(formatter, "unknown preset: {name}"),
            Self::InvalidField { field, message } => {
                write!(formatter, "invalid preset field {field}: {message}")
            }
        }
    }
}

impl std::error::Error for DspError {}

/// Check that every preset field is inside its documented range.
///
/// # Errors
///
/// Returns [`DspError::InvalidField`] naming the first bad field.
pub fn validate(preset: &Preset) -> Result<(), DspError> {
    let invalid = |field: &'static str, message: &str| DspError::InvalidField {
        field,
        message: String::from(message),
    };
    if !(2..=24).contains(&preset.bands) {
        return Err(invalid("bands", "must be 2..=24"));
    }
    for (field, value, range) in [
        ("band_gain", preset.band_gain, 0.0..=2.0),
        ("carrier_gain", preset.carrier_gain, 0.0..=2.0),
        ("pitch", preset.pitch, -12.0..=12.0),
        ("formant", preset.formant, 0.5..=2.0),
        ("distortion", preset.distortion, 0.0..=1.0),
        ("contour", preset.contour, 0.0..=1.0),
        ("breath", preset.breath, 0.0..=1.0),
        ("vibrato", preset.vibrato, 0.0..=1.0),
        ("compression", preset.compression, 0.0..=1.0),
        ("chorus", preset.chorus, 0.0..=1.0),
        ("dry_mix", preset.dry_mix, 0.0..=1.0),
        ("output_gain", preset.output_gain, 0.0..=2.0),
        ("band_bias", preset.band_bias, -2.0..=2.0),
    ] {
        if !range.contains(&value) {
            return Err(DspError::InvalidField {
                field,
                message: format!("value {value} out of range"),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;
    use crate::preset::Preset;

    #[test]
    fn accepts_all_built_in_presets() {
        for preset in Preset::all() {
            validate(&preset).expect("built-in preset must be valid");
        }
    }

    #[test]
    fn rejects_missing_band_count() {
        let preset = Preset {
            bands: 99,
            ..Preset::neutral()
        };
        assert!(validate(&preset).is_err());
    }

    #[test]
    fn rejects_out_of_range_pitch() {
        let preset = Preset {
            pitch: 99.0,
            ..Preset::neutral()
        };
        assert!(validate(&preset).is_err());
    }
}
