use serde::{Deserialize, Serialize};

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
        }
    }

    /// Short robotic voice: wide bands, strong distortion.
    #[must_use]
    pub fn robot() -> Self {
        Self {
            name: String::from("robot"),
            distortion: 0.7,
            chorus: 0.2,
            dry_mix: 0.1,
            ..Self::neutral()
        }
    }

    /// High alien voice: raised pitch and formant, heavy chorus.
    #[must_use]
    pub fn alien() -> Self {
        Self {
            name: String::from("alien"),
            pitch: 5.0,
            formant: 1.4,
            distortion: 0.3,
            chorus: 0.8,
            dry_mix: 0.1,
            ..Self::neutral()
        }
    }

    /// Low monster voice: lowered pitch, dark formant, grit.
    #[must_use]
    pub fn monster() -> Self {
        Self {
            name: String::from("monster"),
            pitch: -7.0,
            formant: 0.6,
            distortion: 0.8,
            dry_mix: 0.3,
            ..Self::neutral()
        }
    }

    /// Gravelly hero voice: low formant, mild pitch drop.
    #[must_use]
    pub fn batman() -> Self {
        Self {
            name: String::from("batman"),
            pitch: -3.0,
            formant: 0.7,
            distortion: 0.6,
            chorus: 0.1,
            dry_mix: 0.2,
            ..Self::neutral()
        }
    }

    /// Drawling cowboy voice: warm formant, gentle chorus.
    #[must_use]
    pub fn cowboy() -> Self {
        Self {
            name: String::from("cowboy"),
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
            distortion: 0.0,
            chorus: 0.0,
            dry_mix: 0.4,
            ..Self::neutral()
        }
    }

    /// Polished singing preset: near-neutral with light chorus.
    #[must_use]
    pub fn singing() -> Self {
        Self {
            name: String::from("singing"),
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
    fn by_name_finds_built_in() {
        assert_eq!(Preset::by_name("clean"), Some(Preset::clean()));
        assert_eq!(Preset::by_name("missing"), None);
    }
}
