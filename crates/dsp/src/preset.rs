use crate::fx::{HIGH_CUT_OFF_HZ, LOW_CUT_OFF_HZ};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/factory.rs"));

/// Carrier oscillator waveform for the synthetic-voice engines.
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

impl Waveform {
    pub const ALL: [Self; 5] = [
        Self::Saw,
        Self::Square,
        Self::Triangle,
        Self::Pulse,
        Self::Glottal,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Saw => "Saw",
            Self::Square => "Square",
            Self::Triangle => "Triangle",
            Self::Pulse => "Pulse",
            Self::Glottal => "Glottal",
        }
    }
}

/// A second layer added to the voice.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Texture {
    /// One voice.
    #[default]
    Solo,
    /// A second, slightly detuned speaker.
    Double,
    /// A harmony a fifth above.
    Fifth,
    /// A layer one octave below.
    Sub,
    /// A dissonant layer a tritone above.
    Ring,
    /// Mostly breath noise.
    Breath,
}

impl Texture {
    pub const ALL: [Self; 6] = [
        Self::Solo,
        Self::Double,
        Self::Fifth,
        Self::Sub,
        Self::Ring,
        Self::Breath,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Solo => "Single voice",
            Self::Double => "Doubled",
            Self::Fifth => "Harmony, fifth up",
            Self::Sub => "Octave below",
            Self::Ring => "Tritone clash",
            Self::Breath => "Breathy",
        }
    }
}

/// How the voice is produced.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// Synthetic carrier at a fixed pitch, shaped by the spoken spectrum.
    /// Files saved before engines existed load as this.
    #[default]
    Vocoder,
    /// Synthetic carrier that follows the performer's pitch.
    Tracked,
    /// The performer's own voice with effects only and no added delay.
    Vocal,
    /// The performer's own voice with its pitch and vocal tract reshaped.
    Morph,
}

impl Engine {
    pub const ALL: [Self; 4] = [Self::Morph, Self::Vocal, Self::Tracked, Self::Vocoder];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Morph => "Voice transformer",
            Self::Vocal => "Natural voice, effects only",
            Self::Tracked => "Synth voice, follows your pitch",
            Self::Vocoder => "Synth voice, fixed pitch",
        }
    }
}

/// Library section a voice appears in.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    People,
    Creatures,
    Machines,
    Scenes,
    Studio,
    /// Voices saved by the user.
    #[default]
    Custom,
}

impl Category {
    pub const ALL: [Self; 6] = [
        Self::People,
        Self::Creatures,
        Self::Machines,
        Self::Scenes,
        Self::Studio,
        Self::Custom,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::People => "People",
            Self::Creatures => "Creatures",
            Self::Machines => "Machines",
            Self::Scenes => "Devices & places",
            Self::Studio => "Studio vocals",
            Self::Custom => "My voices",
        }
    }
}

/// Notes that pitch correction may land on.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    #[default]
    Chromatic,
    Major,
    Minor,
    Pentatonic,
}

impl Scale {
    pub const ALL: [Self; 4] = [Self::Chromatic, Self::Major, Self::Minor, Self::Pentatonic];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Chromatic => "Chromatic",
            Self::Major => "Major",
            Self::Minor => "Minor",
            Self::Pentatonic => "Pentatonic",
        }
    }

    /// Semitone offsets from the key note.
    #[must_use]
    pub const fn degrees(self) -> &'static [u8] {
        match self {
            Self::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::Pentatonic => &[0, 2, 4, 7, 9],
        }
    }
}

/// Note names for the pitch-correction key, indexed by semitone above C.
pub const KEY_NAMES: [&str; 12] = [
    "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
];

const DEFAULT_COLOR: [u8; 3] = [201, 180, 255];
const DEFAULT_MID_HZ: f32 = 1200.0;
const DEFAULT_RING_HZ: f32 = 60.0;
const DEFAULT_ECHO_MS: f32 = 180.0;
const DEFAULT_ECHO_FEEDBACK: f32 = 0.3;
const DEFAULT_ROOM: f32 = 0.5;
const DEFAULT_BANDS: usize = 18;

fn natural_contour() -> f32 {
    1.0
}
fn default_color() -> [u8; 3] {
    DEFAULT_COLOR
}
fn default_mid_hz() -> f32 {
    DEFAULT_MID_HZ
}
fn default_low_cut() -> f32 {
    LOW_CUT_OFF_HZ
}
fn default_high_cut() -> f32 {
    HIGH_CUT_OFF_HZ
}
fn default_ring_hz() -> f32 {
    DEFAULT_RING_HZ
}
fn default_echo_ms() -> f32 {
    DEFAULT_ECHO_MS
}
fn default_echo_feedback() -> f32 {
    DEFAULT_ECHO_FEEDBACK
}
fn default_room() -> f32 {
    DEFAULT_ROOM
}
fn default_bands() -> usize {
    DEFAULT_BANDS
}
fn unity() -> f32 {
    1.0
}

/// One voice: an engine plus its character and effect settings.
/// Every field is a plain value so voices round-trip through JSON. Fields
/// added after 0.1.0 have defaults, so older files keep loading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    /// Stable identifier, e.g. `deep-monster`. Used by the CLI, OSC and MIDI.
    pub name: String,
    /// Display name. Empty derives one from `name`.
    #[serde(default)]
    pub title: String,
    /// A few words under the display name.
    #[serde(default)]
    pub tagline: String,
    /// One sentence describing the sound.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: Category,
    /// Cover color as sRGB.
    #[serde(default = "default_color")]
    pub color: [u8; 3],
    #[serde(default)]
    pub engine: Engine,
    /// Pitch shift in semitones (-12..=12).
    #[serde(default)]
    pub pitch: f32,
    /// Vocal-tract scale (0.5..=2). Below 1 sounds larger, above 1 smaller.
    #[serde(default = "unity")]
    pub formant: f32,
    /// Intonation range (0..=2). 0 is monotone, 1 natural, 2 exaggerated.
    #[serde(default = "natural_contour")]
    pub contour: f32,
    /// Periodic pitch wobble (0..=1).
    #[serde(default)]
    pub vibrato: f32,
    /// Gravel from weakened, unsteady glottal pulses (0..=1).
    #[serde(default)]
    pub growl: f32,
    /// Whisper mixed in place of the voiced sound (0..=1).
    #[serde(default)]
    pub breath: f32,
    /// Pitch-correction strength (0..=1). 1 snaps to the scale.
    #[serde(default)]
    pub tune: f32,
    /// Key note for pitch correction, in semitones above C (0..=11).
    #[serde(default)]
    pub tune_key: u8,
    #[serde(default)]
    pub tune_scale: Scale,
    #[serde(default)]
    pub texture: Texture,
    /// Carrier waveform for the synthetic engines.
    #[serde(default)]
    pub waveform: Waveform,
    /// Spectral detail of the synthetic engines (2..=24).
    #[serde(default = "default_bands")]
    pub bands: usize,
    /// Synthetic voice level (0..=2).
    #[serde(default = "unity")]
    pub band_gain: f32,
    /// Carrier level (0..=2).
    #[serde(default = "unity")]
    pub carrier_gain: f32,
    /// Brightness (-2..=2). Positive favors highs.
    #[serde(default)]
    pub band_bias: f32,
    /// Compressor amount with makeup gain (0..=1).
    #[serde(default)]
    pub compression: f32,
    /// Saturation drive (0..=1).
    #[serde(default)]
    pub distortion: f32,
    /// Sample-rate and bit-depth reduction (0..=1).
    #[serde(default)]
    pub crush: f32,
    /// Ring-modulator depth (0..=1).
    #[serde(default)]
    pub ring: f32,
    /// Ring-modulator frequency in Hz (10..=2000).
    #[serde(default = "default_ring_hz")]
    pub ring_hz: f32,
    /// Low shelf in dB (-18..=18).
    #[serde(default)]
    pub eq_low: f32,
    /// Mid peak in dB (-18..=18).
    #[serde(default)]
    pub eq_mid: f32,
    /// Mid peak center in Hz (200..=6000).
    #[serde(default = "default_mid_hz")]
    pub eq_mid_hz: f32,
    /// High shelf in dB (-18..=18).
    #[serde(default)]
    pub eq_high: f32,
    /// High-pass corner in Hz (20..=2000). 20 is off.
    #[serde(default = "default_low_cut")]
    pub low_cut: f32,
    /// Low-pass corner in Hz (1000..=20000). 20000 is off.
    #[serde(default = "default_high_cut")]
    pub high_cut: f32,
    /// Chorus depth (0..=1).
    #[serde(default)]
    pub chorus: f32,
    /// Echo level (0..=1).
    #[serde(default)]
    pub echo: f32,
    /// Echo time in milliseconds (20..=1000).
    #[serde(default = "default_echo_ms")]
    pub echo_ms: f32,
    /// Echo repeats (0..=0.9).
    #[serde(default = "default_echo_feedback")]
    pub echo_feedback: f32,
    /// Reverb level (0..=1).
    #[serde(default)]
    pub reverb: f32,
    /// Reverb room size (0..=1).
    #[serde(default = "default_room")]
    pub room: f32,
    /// Unprocessed voice mixed in (0..=1). 0 is fully transformed.
    #[serde(default)]
    pub dry_mix: f32,
    /// Final output gain (0..=2).
    #[serde(default = "unity")]
    pub output_gain: f32,
}

impl Preset {
    /// Neutral base: fixed-pitch synthetic voice, no effects.
    #[must_use]
    pub fn neutral() -> Self {
        Self {
            name: String::from("neutral"),
            title: String::new(),
            tagline: String::new(),
            description: String::new(),
            category: Category::Custom,
            color: DEFAULT_COLOR,
            engine: Engine::Vocoder,
            pitch: 0.0,
            formant: 1.0,
            contour: 1.0,
            vibrato: 0.0,
            growl: 0.0,
            breath: 0.0,
            tune: 0.0,
            tune_key: 0,
            tune_scale: Scale::Chromatic,
            texture: Texture::Solo,
            waveform: Waveform::Saw,
            bands: 12,
            band_gain: 1.0,
            carrier_gain: 1.0,
            band_bias: 0.0,
            compression: 0.0,
            distortion: 0.0,
            crush: 0.0,
            ring: 0.0,
            ring_hz: DEFAULT_RING_HZ,
            eq_low: 0.0,
            eq_mid: 0.0,
            eq_mid_hz: DEFAULT_MID_HZ,
            eq_high: 0.0,
            low_cut: LOW_CUT_OFF_HZ,
            high_cut: HIGH_CUT_OFF_HZ,
            chorus: 0.0,
            echo: 0.0,
            echo_ms: DEFAULT_ECHO_MS,
            echo_feedback: DEFAULT_ECHO_FEEDBACK,
            reverb: 0.0,
            room: DEFAULT_ROOM,
            dry_mix: 0.2,
            output_gain: 1.0,
        }
    }

    /// Starting point for a new voice: the performer's own voice, unchanged.
    #[must_use]
    pub fn natural() -> Self {
        Self {
            name: String::from("my-voice"),
            engine: Engine::Morph,
            dry_mix: 0.0,
            ..Self::neutral()
        }
    }

    /// Factory voices, grouped by category and sorted by display name.
    ///
    /// # Panics
    /// Panics if a shipped preset file does not match the schema. The test
    /// suite loads every file, so a release build cannot reach this.
    #[must_use]
    pub fn all() -> &'static [Self] {
        static VOICES: OnceLock<Vec<Preset>> = OnceLock::new();
        VOICES.get_or_init(|| {
            let mut voices: Vec<Self> = FACTORY
                .iter()
                .map(|(file, json)| {
                    let voice: Self = serde_json::from_str(json)
                        .unwrap_or_else(|error| panic!("factory preset {file}: {error}"));
                    assert_eq!(&voice.name, file, "preset name must match its file name");
                    voice
                })
                .collect();
            voices.sort_by_key(|v| {
                (
                    Category::ALL.iter().position(|c| *c == v.category),
                    v.display_title(),
                )
            });
            voices
        })
    }

    /// Look up a factory voice by identifier.
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        Self::all()
            .iter()
            .find(|preset| preset.name == name)
            .cloned()
    }

    /// The display name, derived from the identifier when no title is set.
    #[must_use]
    pub fn display_title(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        self.name
            .split(['-', '_', ' '])
            .filter(|word| !word.is_empty())
            .map(|word| {
                let mut letters = word.chars();
                letters.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(letters).collect()
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// True when the voice is the performer's own, reshaped or untouched.
    #[must_use]
    pub fn keeps_natural_voice(&self) -> bool {
        matches!(self.engine, Engine::Morph | Engine::Vocal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factory_voices_have_unique_names_and_complete_library_cards() {
        let mut names: Vec<_> = Preset::all().iter().map(|p| p.name.as_str()).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "duplicate preset names");
        for voice in Preset::all() {
            assert_ne!(
                voice.category,
                Category::Custom,
                "{} needs a category",
                voice.name
            );
            assert!(!voice.tagline.is_empty(), "{} needs a tagline", voice.name);
            assert!(
                !voice.description.is_empty(),
                "{} needs a description",
                voice.name
            );
        }
    }

    #[test]
    fn every_library_section_has_voices() {
        for category in Category::ALL {
            let filled = Preset::all().iter().any(|p| p.category == category);
            assert_eq!(filled, category != Category::Custom, "{category:?}");
        }
    }

    #[test]
    fn the_first_release_voices_are_still_present() {
        for name in [
            "robot",
            "alien",
            "monster",
            "batman",
            "cowboy",
            "deep-monster",
            "clean",
            "singing",
        ] {
            assert!(Preset::by_name(name).is_some(), "{name} was removed");
        }
        assert_eq!(Preset::by_name("missing"), None);
    }

    #[test]
    fn people_and_creatures_transform_the_real_voice() {
        for voice in Preset::all() {
            if matches!(voice.category, Category::People | Category::Creatures) {
                assert_eq!(
                    voice.engine,
                    Engine::Morph,
                    "{} must reshape the performer's voice, not replace it with a synth",
                    voice.name
                );
            }
        }
    }

    #[test]
    fn serde_round_trip_preserves_preset() {
        for preset in Preset::all() {
            let json = serde_json::to_string(preset).expect("serialize preset");
            let back: Preset = serde_json::from_str(&json).expect("deserialize preset");
            assert_eq!(*preset, back);
        }
    }

    #[test]
    fn first_release_files_load_with_neutral_defaults() {
        let json = r#"{"name":"legacy","bands":12,"band_gain":1.0,"carrier_gain":1.0,"pitch":0.0,"formant":1.0,"distortion":0.0,"chorus":0.0,"dry_mix":0.2,"output_gain":1.0}"#;
        let preset: Preset = serde_json::from_str(json).expect("parse legacy preset");
        assert_eq!(preset.engine, Engine::Vocoder);
        assert_eq!(preset.waveform, Waveform::Saw);
        assert_eq!(preset.category, Category::Custom);
        assert_eq!(
            Preset {
                name: String::from("neutral"),
                ..preset
            },
            Preset::neutral()
        );
    }

    #[test]
    fn display_title_falls_back_to_the_identifier() {
        let voice = Preset {
            name: String::from("deep-space_radio"),
            ..Preset::neutral()
        };
        assert_eq!(voice.display_title(), "Deep Space Radio");
        let titled = Preset {
            title: String::from("Ring Announcer"),
            ..voice
        };
        assert_eq!(titled.display_title(), "Ring Announcer");
    }
}
