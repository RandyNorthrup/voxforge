use std::fmt;

use crate::param::Param;
use crate::preset::Preset;

const BANDS: std::ops::RangeInclusive<usize> = 2..=24;
const KEYS: u8 = 12;
const MAX_NAME: usize = 64;
const MAX_TEXT: usize = 200;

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
    let invalid = |field: &'static str, message: String| DspError::InvalidField { field, message };
    let name = preset.name.as_str();
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if name.is_empty() || name.len() > MAX_NAME || !name.chars().all(plain) {
        return Err(invalid(
            "name",
            format!("use 1 to {MAX_NAME} lowercase letters, digits, hyphens or underscores"),
        ));
    }
    for (field, text) in [
        ("title", &preset.title),
        ("tagline", &preset.tagline),
        ("description", &preset.description),
    ] {
        if text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
            return Err(invalid(
                field,
                format!("use at most {MAX_TEXT} printable characters"),
            ));
        }
    }
    if !BANDS.contains(&preset.bands) {
        return Err(invalid(
            "bands",
            format!("must be {}..={}", BANDS.start(), BANDS.end()),
        ));
    }
    if preset.tune_key >= KEYS {
        return Err(invalid("tune_key", String::from("must be 0..=11")));
    }
    for param in Param::ALL {
        let spec = param.spec();
        let value = param.get(preset);
        if !(spec.min..=spec.max).contains(&value) {
            return Err(invalid(
                spec.id,
                format!("value {value} is outside {}..={}", spec.min, spec.max),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate;
    use crate::param::Param;
    use crate::preset::Preset;

    #[test]
    fn accepts_all_built_in_presets() {
        for preset in Preset::all() {
            validate(preset).unwrap_or_else(|error| panic!("{}: {error}", preset.name));
        }
    }

    #[test]
    fn rejects_every_control_outside_its_range_and_non_finite_values() {
        for param in Param::ALL {
            let spec = param.spec();
            for bad in [spec.max + 1.0, spec.min - 1.0, f32::NAN, f32::INFINITY] {
                let mut preset = Preset::neutral();
                // Write past the clamping setter the way a hand-edited file would.
                let mut json = serde_json::to_value(&preset).expect("serialize");
                json[spec.id] = if bad.is_finite() {
                    serde_json::json!(bad)
                } else {
                    serde_json::Value::Null
                };
                match serde_json::from_value::<Preset>(json) {
                    Ok(loaded) => preset = loaded,
                    // Non-finite numbers cannot be written in JSON at all.
                    Err(_) => continue,
                }
                let error = validate(&preset).expect_err("out-of-range value must fail");
                assert!(error.to_string().contains(spec.id), "{error}");
            }
        }
    }

    #[test]
    fn rejects_bad_band_counts_keys_and_names() {
        let base = Preset::neutral();
        assert!(validate(&Preset {
            bands: 99,
            ..base.clone()
        })
        .is_err());
        assert!(validate(&Preset {
            bands: 1,
            ..base.clone()
        })
        .is_err());
        assert!(validate(&Preset {
            tune_key: 12,
            ..base.clone()
        })
        .is_err());
        for name in ["", "Has Space", "../escape", "semi;colon"] {
            let preset = Preset {
                name: name.into(),
                ..base.clone()
            };
            assert!(validate(&preset).is_err(), "{name:?} must be rejected");
        }
        let long = Preset {
            description: "x".repeat(201),
            ..base
        };
        assert!(validate(&long).is_err());
    }
}
