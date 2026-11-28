use serde::{Deserialize, Serialize};

/// Carrier oscillator waveform. Each preset gets a distinct character.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Waveform {
    /// Sawtooth: rich harmonics, the classic talkbox voice.
    #[default]
    Saw,
    /// Square: hard, digital, robotic.
    Square,
    /// Triangle: soft and mellow.
    Triangle,
}

/// One vocoder preset: band gains plus post filter effects.
/// All fields are plain values so presets can round-trip through JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    /// Display name, e.g. `robot`.
    pub name: String,
    /// Number of analysis bands (2..=24).
    pub bands: usize,
    /// Analysis band gain (0.0..=2.0).
    pub band_gain: f32,
    /// Carrier oscillator gain (0.0..=2.0).
    pub carrier_gain: f32,
    /// Pitch shift in semitones (-12.0..=12.0).
    pub pitch: f32,
    /// Formant multiplier (0.5..=2.0). 1.0 is neutral.
    pub formant: f32,
    /// Distortion drive (0.0..=1.0). 0.0 is clean.
    pub distortion: f32,
    /// Chorus depth (0.0..=1.0). 0.0 is off.
    pub chorus: f32,
    /// Dry mix (0.0..=1.0). 0.0 is fully wet, 1.0 is fully dry.
    pub dry_mix: f32,
    /// Final output gain (0.0..=2.0).
    pub output_gain: f32,
    /// Carrier waveform (old files without it default to `saw`).
    #[serde(default)]
    pub waveform: Waveform,
    /// Band emphasis (-2.0..=2.0). Positive favors high bands, negative
    /// favors low bands. Old files default to 0.0.
    #[serde(default)]
    pub band_bias: f32,
}

impl Preset {
    /// Neutral base with formant 1.0 and no effects.
    #[must_use]
    pub fn neutral() -> Self {
        Self {
            name: String::from("neutral"),
            bands: 12,
            band_gain: 1.0,
            carrier_gain: 1.0,
            pitch: 0.0,
            formant: 1.0,
            distortion: 0.0,
            chorus: 0.0,
            dry_mix: 0.2,
            output_gain: 1.0,
            waveform: Waveform::Saw,
            band_bias: 0.0,
        }
    }

    /// Short robotic voice: hard square carrier, bright bands, grit.
    #[must_use]
    pub fn robot() -> Self {
        Self {
            name: String::from("robot"),
            waveform: Waveform::Square,
            band_bias: 0.6,
            distortion: 0.7,
            chorus: 0.2,
            dry_mix: 0.1,
            ..Self::neutral()
        }
    }

    /// High alien voice: mellow triangle, raised pitch and formant,
    /// heavy chorus, bright bands.
    #[must_use]
    pub fn alien() -> Self {
        Self {
            name: String::from("alien"),
            waveform: Waveform::Triangle,
            band_bias: 0.9,
            pitch: 5.0,
            formant: 1.4,
            distortion: 0.3,
            chorus: 0.8,
            dry_mix: 0.1,
            ..Self::neutral()
        }
    }

    /// Low monster voice: saw through dark bands, lowered pitch, grit.
    #[must_use]
    pub fn monster() -> Self {
        Self {
            name: String::from("monster"),
            band_bias: -1.2,
            pitch: -7.0,
            formant: 0.6,
            distortion: 0.8,
            dry_mix: 0.3,
            ..Self::neutral()
        }
    }

    /// Gravelly hero voice: square through dark bands, low formant.
    #[must_use]
    pub fn batman() -> Self {
        Self {
            name: String::from("batman"),
            waveform: Waveform::Square,
            band_bias: -0.8,
            pitch: -3.0,
            formant: 0.7,
            distortion: 0.6,
            chorus: 0.1,
            dry_mix: 0.2,
            ..Self::neutral()
        }
    }

    /// Drawling cowboy voice: warm saw, gentle chorus, dark-ish bands.
    #[must_use]
    pub fn cowboy() -> Self {
        Self {
            name: String::from("cowboy"),
            band_bias: -0.4,
            pitch: -2.0,
            formant: 0.9,
            distortion: 0.4,
            chorus: 0.4,
            dry_mix: 0.25,
            ..Self::neutral()
        }
    }

    /// Extreme deep monster: full octave down, darkest formant.
    #[must_use]
    pub fn deep_monster() -> Self {
        Self {
            name: String::from("deep-monster"),
            band_bias: -1.8,
            pitch: -12.0,
            formant: 0.5,
            distortion: 1.0,
            chorus: 0.3,
            dry_mix: 0.2,
            ..Self::neutral()
        }
    }

    /// Clean talkbox-style preset for voice-over: minimal effects.
    #[must_use]
    pub fn clean() -> Self {
        Self {
            name: String::from("clean"),
            band_bias: 0.2,
            distortion: 0.0,
            chorus: 0.0,
            dry_mix: 0.4,
            ..Self::neutral()
        }
    }

    /// Polished singing preset: mellow, near-neutral, light chorus.
    #[must_use]
    pub fn singing() -> Self {
        Self {
            name: String::from("singing"),
            waveform: Waveform::Triangle,
            band_bias: 0.2,
            formant: 1.1,
            distortion: 0.1,
            chorus: 0.15,
            dry_mix: 0.3,
            ..Self::neutral()
        }
    }

    /// All built-in presets in display order.
    #[must_use]
    pub fn all() -> Vec<Self> {
        vec![
            Self::robot(),
            Self::alien(),
            Self::monster(),
            Self::batman(),
            Self::cowboy(),
            Self::deep_monster(),
            Self::clean(),
            Self::singing(),
        ]
    }

    /// Look up a built-in preset by name.
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|preset| preset.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::Preset;

    #[test]
    fn all_presets_have_unique_names() {
        let names: Vec<_> = Preset::all()
            .iter()
            .map(|preset| preset.name.clone())
            .collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len());
    }

    #[test]
    fn serde_round_trip_preserves_preset() {
        let preset = Preset::robot();
        let json = serde_json::to_string(&preset).expect("serialize preset");
        let back: Preset = serde_json::from_str(&json).expect("deserialize preset");
        assert_eq!(preset, back);
    }

    #[test]
    fn old_json_without_waveform_defaults_to_saw() {
        let json = r#"{"name":"legacy","bands":12,"band_gain":1.0,"carrier_gain":1.0,"pitch":0.0,"formant":1.0,"distortion":0.0,"chorus":0.0,"dry_mix":0.2,"output_gain":1.0}"#;
        let preset: Preset = serde_json::from_str(json).expect("parse legacy preset");
        assert_eq!(preset.waveform, super::Waveform::Saw);
        assert_eq!(preset.band_bias, 0.0);
    }

    #[test]
    fn by_name_finds_built_in() {
        assert_eq!(Preset::by_name("clean"), Some(Preset::clean()));
        assert_eq!(Preset::by_name("missing"), None);
    }
}
