//! The continuous controls of a voice, in one table. Validation, the studio
//! sliders, MIDI assignments, OSC and CLI overrides all read these ranges.
use crate::preset::{Engine, Preset};

/// A continuous voice control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Param {
    Pitch,
    Formant,
    Contour,
    Vibrato,
    Growl,
    Breath,
    Tune,
    Brightness,
    BandGain,
    CarrierGain,
    Compression,
    Drive,
    Crush,
    Ring,
    RingHz,
    EqLow,
    EqMid,
    EqMidHz,
    EqHigh,
    LowCut,
    HighCut,
    Chorus,
    Echo,
    EchoMs,
    EchoFeedback,
    Reverb,
    Room,
    DryMix,
    OutputGain,
}

/// Where a control sits in the studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Voice,
    Synth,
    Tone,
    Texture,
    Space,
    Output,
}

impl Group {
    pub const ALL: [Self; 6] = [
        Self::Voice,
        Self::Synth,
        Self::Tone,
        Self::Texture,
        Self::Space,
        Self::Output,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Voice => "Voice",
            Self::Synth => "Synth voice",
            Self::Tone => "Tone",
            Self::Texture => "Grit and motion",
            Self::Space => "Space",
            Self::Output => "Output",
        }
    }
}

/// Name, range and unit of a control.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    /// The JSON field name, also used by OSC and the CLI.
    pub id: &'static str,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub unit: &'static str,
    pub group: Group,
}

const fn spec(
    id: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    unit: &'static str,
    group: Group,
) -> Spec {
    Spec {
        id,
        label,
        min,
        max,
        unit,
        group,
    }
}

impl Param {
    pub const ALL: [Self; 29] = [
        Self::Pitch,
        Self::Formant,
        Self::Contour,
        Self::Vibrato,
        Self::Growl,
        Self::Breath,
        Self::Tune,
        Self::BandGain,
        Self::CarrierGain,
        Self::Brightness,
        Self::EqLow,
        Self::EqMid,
        Self::EqMidHz,
        Self::EqHigh,
        Self::LowCut,
        Self::HighCut,
        Self::Compression,
        Self::Drive,
        Self::Crush,
        Self::Ring,
        Self::RingHz,
        Self::Chorus,
        Self::Echo,
        Self::EchoMs,
        Self::EchoFeedback,
        Self::Reverb,
        Self::Room,
        Self::DryMix,
        Self::OutputGain,
    ];

    #[must_use]
    pub const fn spec(self) -> Spec {
        match self {
            Self::Pitch => spec("pitch", "Pitch", -12.0, 12.0, " st", Group::Voice),
            Self::Formant => spec("formant", "Formant", 0.5, 2.0, "×", Group::Voice),
            Self::Contour => spec("contour", "Intonation", 0.0, 2.0, "×", Group::Voice),
            Self::Vibrato => spec("vibrato", "Vibrato", 0.0, 1.0, "", Group::Voice),
            Self::Growl => spec("growl", "Growl", 0.0, 1.0, "", Group::Voice),
            Self::Breath => spec("breath", "Whisper", 0.0, 1.0, "", Group::Voice),
            Self::Tune => spec("tune", "Pitch correction", 0.0, 1.0, "", Group::Voice),
            Self::BandGain => spec("band_gain", "Voice level", 0.0, 2.0, "×", Group::Synth),
            Self::CarrierGain => spec("carrier_gain", "Carrier level", 0.0, 2.0, "×", Group::Synth),
            Self::Brightness => spec("band_bias", "Brightness", -2.0, 2.0, "", Group::Tone),
            Self::EqLow => spec("eq_low", "Bass", -18.0, 18.0, " dB", Group::Tone),
            Self::EqMid => spec("eq_mid", "Mid", -18.0, 18.0, " dB", Group::Tone),
            Self::EqMidHz => spec(
                "eq_mid_hz",
                "Mid frequency",
                200.0,
                6000.0,
                " Hz",
                Group::Tone,
            ),
            Self::EqHigh => spec("eq_high", "Treble", -18.0, 18.0, " dB", Group::Tone),
            Self::LowCut => spec("low_cut", "Low cut", 20.0, 2000.0, " Hz", Group::Tone),
            Self::HighCut => spec("high_cut", "High cut", 1000.0, 20_000.0, " Hz", Group::Tone),
            Self::Compression => spec("compression", "Compression", 0.0, 1.0, "", Group::Texture),
            Self::Drive => spec("distortion", "Drive", 0.0, 1.0, "", Group::Texture),
            Self::Crush => spec("crush", "Bit crush", 0.0, 1.0, "", Group::Texture),
            Self::Ring => spec("ring", "Ring mod", 0.0, 1.0, "", Group::Texture),
            Self::RingHz => spec(
                "ring_hz",
                "Ring frequency",
                10.0,
                2000.0,
                " Hz",
                Group::Texture,
            ),
            Self::Chorus => spec("chorus", "Chorus", 0.0, 1.0, "", Group::Texture),
            Self::Echo => spec("echo", "Echo", 0.0, 1.0, "", Group::Space),
            Self::EchoMs => spec("echo_ms", "Echo time", 20.0, 1000.0, " ms", Group::Space),
            Self::EchoFeedback => spec("echo_feedback", "Echo repeats", 0.0, 0.9, "", Group::Space),
            Self::Reverb => spec("reverb", "Reverb", 0.0, 1.0, "", Group::Space),
            Self::Room => spec("room", "Room size", 0.0, 1.0, "", Group::Space),
            Self::DryMix => spec("dry_mix", "Dry mix", 0.0, 1.0, "", Group::Output),
            Self::OutputGain => spec("output_gain", "Output gain", 0.0, 2.0, "×", Group::Output),
        }
    }

    /// Find a control by its JSON field name.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.spec().id == id)
    }

    fn field(self, p: &mut Preset) -> &mut f32 {
        match self {
            Self::Pitch => &mut p.pitch,
            Self::Formant => &mut p.formant,
            Self::Contour => &mut p.contour,
            Self::Vibrato => &mut p.vibrato,
            Self::Growl => &mut p.growl,
            Self::Breath => &mut p.breath,
            Self::Tune => &mut p.tune,
            Self::Brightness => &mut p.band_bias,
            Self::BandGain => &mut p.band_gain,
            Self::CarrierGain => &mut p.carrier_gain,
            Self::Compression => &mut p.compression,
            Self::Drive => &mut p.distortion,
            Self::Crush => &mut p.crush,
            Self::Ring => &mut p.ring,
            Self::RingHz => &mut p.ring_hz,
            Self::EqLow => &mut p.eq_low,
            Self::EqMid => &mut p.eq_mid,
            Self::EqMidHz => &mut p.eq_mid_hz,
            Self::EqHigh => &mut p.eq_high,
            Self::LowCut => &mut p.low_cut,
            Self::HighCut => &mut p.high_cut,
            Self::Chorus => &mut p.chorus,
            Self::Echo => &mut p.echo,
            Self::EchoMs => &mut p.echo_ms,
            Self::EchoFeedback => &mut p.echo_feedback,
            Self::Reverb => &mut p.reverb,
            Self::Room => &mut p.room,
            Self::DryMix => &mut p.dry_mix,
            Self::OutputGain => &mut p.output_gain,
        }
    }

    #[must_use]
    pub fn get(self, p: &Preset) -> f32 {
        match self {
            Self::Pitch => p.pitch,
            Self::Formant => p.formant,
            Self::Contour => p.contour,
            Self::Vibrato => p.vibrato,
            Self::Growl => p.growl,
            Self::Breath => p.breath,
            Self::Tune => p.tune,
            Self::Brightness => p.band_bias,
            Self::BandGain => p.band_gain,
            Self::CarrierGain => p.carrier_gain,
            Self::Compression => p.compression,
            Self::Drive => p.distortion,
            Self::Crush => p.crush,
            Self::Ring => p.ring,
            Self::RingHz => p.ring_hz,
            Self::EqLow => p.eq_low,
            Self::EqMid => p.eq_mid,
            Self::EqMidHz => p.eq_mid_hz,
            Self::EqHigh => p.eq_high,
            Self::LowCut => p.low_cut,
            Self::HighCut => p.high_cut,
            Self::Chorus => p.chorus,
            Self::Echo => p.echo,
            Self::EchoMs => p.echo_ms,
            Self::EchoFeedback => p.echo_feedback,
            Self::Reverb => p.reverb,
            Self::Room => p.room,
            Self::DryMix => p.dry_mix,
            Self::OutputGain => p.output_gain,
        }
    }

    /// Store a value, held inside the control's range.
    pub fn set(self, p: &mut Preset, value: f32) {
        let spec = self.spec();
        if value.is_finite() {
            *self.field(p) = value.clamp(spec.min, spec.max);
        }
    }

    /// Position of the current value inside the range, from 0 to 1.
    #[must_use]
    pub fn normalized(self, p: &Preset) -> f32 {
        let spec = self.spec();
        ((self.get(p) - spec.min) / (spec.max - spec.min)).clamp(0.0, 1.0)
    }

    /// Store a position inside the range, from 0 to 1.
    pub fn set_normalized(self, p: &mut Preset, position: f32) {
        let spec = self.spec();
        self.set(
            p,
            spec.min + position.clamp(0.0, 1.0) * (spec.max - spec.min),
        );
    }

    /// Whether the control changes the sound of an engine.
    #[must_use]
    pub const fn applies(self, engine: Engine) -> bool {
        match self {
            Self::Pitch | Self::Formant | Self::Vibrato | Self::Breath => {
                !matches!(engine, Engine::Vocal)
            }
            Self::Contour => matches!(engine, Engine::Morph | Engine::Tracked),
            Self::Growl | Self::Tune => matches!(engine, Engine::Morph),
            Self::BandGain | Self::CarrierGain => {
                matches!(engine, Engine::Vocoder | Engine::Tracked)
            }
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_unique_and_match_the_saved_field_names() {
        let json = serde_json::to_value(Preset::neutral()).expect("serialize");
        let fields = json.as_object().expect("preset object");
        for (i, param) in Param::ALL.into_iter().enumerate() {
            let spec = param.spec();
            assert!(spec.min < spec.max, "{} range", spec.id);
            assert!(
                fields.contains_key(spec.id),
                "{} is not a preset field",
                spec.id
            );
            assert_eq!(Param::from_id(spec.id), Some(param));
            assert!(
                Param::ALL[..i]
                    .iter()
                    .all(|other| other.spec().id != spec.id),
                "{} is listed twice",
                spec.id
            );
        }
    }

    #[test]
    fn set_clamps_and_round_trips_through_normalized_positions() {
        let mut voice = Preset::neutral();
        for param in Param::ALL {
            let spec = param.spec();
            param.set(&mut voice, spec.max + 100.0);
            assert_eq!(param.get(&voice).to_bits(), spec.max.to_bits());
            param.set(&mut voice, f32::NAN);
            assert_eq!(param.get(&voice).to_bits(), spec.max.to_bits());
            param.set_normalized(&mut voice, 0.0);
            assert_eq!(param.get(&voice).to_bits(), spec.min.to_bits());
            param.set_normalized(&mut voice, 0.5);
            assert!((param.normalized(&voice) - 0.5).abs() < 1e-5);
        }
    }

    #[test]
    fn engine_specific_controls_are_hidden_where_they_do_nothing() {
        assert!(Param::Growl.applies(Engine::Morph));
        assert!(!Param::Growl.applies(Engine::Vocoder));
        assert!(!Param::Pitch.applies(Engine::Vocal));
        assert!(Param::CarrierGain.applies(Engine::Tracked));
        assert!(!Param::CarrierGain.applies(Engine::Morph));
        assert!(Param::Reverb.applies(Engine::Vocal));
    }
}
