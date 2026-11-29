//! Offline rendering of a whole recording on its original timeline.
use crate::dsp::{Input, PlayedKeys, Vocoder};
use crate::preset::Preset;

/// Render a mono recording through a voice, singing any held notes.
///
/// The output has the same length as the input. The engine delay is removed,
/// so the first and last syllables stay where they were recorded.
#[must_use]
pub fn render(
    samples: &[f32],
    preset: &Preset,
    rate: f32,
    input: Input,
    keys: PlayedKeys,
) -> Vec<f32> {
    let mut voice = Vocoder::new(rate);
    voice.set_input(input);
    voice.set_keys(keys);
    let delay = Vocoder::latency_frames(preset, rate);
    let mut output = vec![0.0; samples.len()];
    voice.process_block(samples, &mut output, preset, rate);
    if delay == 0 || output.is_empty() {
        return output;
    }
    // Flush the delayed remainder, then slide everything back into place.
    let mut tail = vec![0.0; delay];
    voice.process_block(&vec![0.0; delay], &mut tail, preset, rate);
    let kept = output.len().saturating_sub(delay);
    let skipped = delay.saturating_sub(output.len());
    if kept > 0 {
        output.copy_within(delay.., 0);
    }
    output[kept..].copy_from_slice(&tail[skipped..]);
    output
}
