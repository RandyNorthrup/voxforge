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
    /// Narrow pulse, rich in upper harmonics.
    Pulse,
    /// Asymmetric glottal pulse used for synthetic speakers.
    Glottal,
}

/// Additional excitation mixed with the carrier before synthesis.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Texture {
    #[default]
    Solo,
    Double,
    Fifth,
    Sub,
    Ring,
    Breath,
}

fn full_contour() -> f32 {
    1.0
}

/// Signal feeding the effects chain. Old presets use the synthesized carrier.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    #[default]
    Vocoder,
    /// Resynthesize with a carrier that follows the voice fundamental.
    Tracked,
    Vocal,
}

/// One vocoder preset: band gains plus post filter effects.
/// All fields are plain values so presets can round-trip through JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    /// Selects synthesis or pitch-preserving vocal processing.
    #[serde(default)]
    pub engine: Engine,
    /// Vocal compressor amount and makeup gain (0..=1).
    #[serde(default)]
    pub compression: f32,
    /// Additional carrier excitation, independent of the input samples.
    #[serde(default)]
    pub texture: Texture,
    /// Amount of natural pitch movement around the character register.
    #[serde(default = "full_contour")]
    pub contour: f32,
    /// Periodic movement in the resynthesized pitch.
    #[serde(default)]
    pub vibrato: f32,
    /// Synthetic aspiration in voiced bands.
    #[serde(default)]
    pub breath: f32,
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
    /// Factory People sketches share a single, unlayered speaker source.
    #[must_use]
    pub fn is_human_sketch(&self) -> bool {
        matches!(
            self.name.as_str(),
            "batman" | "cowboy" | "detective" | "elder" | "herald" | "ringmaster"
        )
    }

    /// Neutral base with formant 1.0 and no effects.
    #[must_use]
    pub fn neutral() -> Self {
        Self {
            name: String::from("neutral"),
            engine: Engine::Vocoder,
            compression: 0.0,
            texture: Texture::Solo,
            contour: 1.0,
            vibrato: 0.0,
            breath: 0.0,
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

    /// Factory robot sound.
    #[must_use]
    pub fn robot() -> Self {
        Self::factory(include_str!("../../../presets/robot.json"))
    }

    /// Factory alien sound.
    #[must_use]
    pub fn alien() -> Self {
        Self::factory(include_str!("../../../presets/alien.json"))
    }

    /// Factory monster sound.
    #[must_use]
    pub fn monster() -> Self {
        Self::factory(include_str!("../../../presets/monster.json"))
    }

    /// Factory batman sound.
    #[must_use]
    pub fn batman() -> Self {
        Self::factory(include_str!("../../../presets/batman.json"))
    }

    /// Factory cowboy sound.
    #[must_use]
    pub fn cowboy() -> Self {
        Self::factory(include_str!("../../../presets/cowboy.json"))
    }

    /// Factory deep-monster sound.
    #[must_use]
    pub fn deep_monster() -> Self {
        Self::factory(include_str!("../../../presets/deep-monster.json"))
    }

    /// Factory clean sound.
    #[must_use]
    pub fn clean() -> Self {
        Self::factory(include_str!("../../../presets/clean.json"))
    }

    /// Factory singing sound.
    #[must_use]
    pub fn singing() -> Self {
        Self::factory(include_str!("../../../presets/singing.json"))
    }

    /// Factory vocal-double sound.
    #[must_use]
    pub fn vocal_double() -> Self {
        Self::factory(include_str!("../../../presets/vocal-double.json"))
    }

    /// Factory voiceover sound.
    #[must_use]
    pub fn voiceover() -> Self {
        Self::factory(include_str!("../../../presets/voiceover.json"))
    }

    /// Factory broadcast sound.
    #[must_use]
    pub fn broadcast() -> Self {
        Self::factory(include_str!("../../../presets/broadcast.json"))
    }

    /// Factory detective mask.
    #[must_use]
    pub fn detective() -> Self {
        Self::factory(include_str!("../../../presets/detective.json"))
    }

    /// Factory elder mask.
    #[must_use]
    pub fn elder() -> Self {
        Self::factory(include_str!("../../../presets/elder.json"))
    }

    /// Factory herald mask.
    #[must_use]
    pub fn herald() -> Self {
        Self::factory(include_str!("../../../presets/herald.json"))
    }

    /// Factory ringmaster mask.
    #[must_use]
    pub fn ringmaster() -> Self {
        Self::factory(include_str!("../../../presets/ringmaster.json"))
    }

    /// Factory goblin mask.
    #[must_use]
    pub fn goblin() -> Self {
        Self::factory(include_str!("../../../presets/goblin.json"))
    }

    /// Factory wraith mask.
    #[must_use]
    pub fn wraith() -> Self {
        Self::factory(include_str!("../../../presets/wraith.json"))
    }

    /// Factory dragon mask.
    #[must_use]
    pub fn dragon() -> Self {
        Self::factory(include_str!("../../../presets/dragon.json"))
    }

    /// Factory pixie mask.
    #[must_use]
    pub fn pixie() -> Self {
        Self::factory(include_str!("../../../presets/pixie.json"))
    }

    /// Factory android mask.
    #[must_use]
    pub fn android() -> Self {
        Self::factory(include_str!("../../../presets/android.json"))
    }

    /// Factory arcade mask.
    #[must_use]
    pub fn arcade() -> Self {
        Self::factory(include_str!("../../../presets/arcade.json"))
    }

    /// Factory mission-control mask.
    #[must_use]
    pub fn mission_control() -> Self {
        Self::factory(include_str!("../../../presets/mission-control.json"))
    }

    /// Factory synth-choir mask.
    #[must_use]
    pub fn synth_choir() -> Self {
        Self::factory(include_str!("../../../presets/synth-choir.json"))
    }

    fn factory(json: &str) -> Self {
        serde_json::from_str(json).expect("factory preset must match the tested schema")
    }

    /// Built-in presets in library order.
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
            Self::vocal_double(),
            Self::voiceover(),
            Self::broadcast(),
            Self::detective(),
            Self::elder(),
            Self::herald(),
            Self::ringmaster(),
            Self::goblin(),
            Self::wraith(),
            Self::dragon(),
            Self::pixie(),
            Self::android(),
            Self::arcade(),
            Self::mission_control(),
            Self::synth_choir(),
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
