//! Bounded numeric conversions for audio rates, buffer sizes and sample clocks.
//!
//! Each helper documents the range that makes its cast exact or safe, so the
//! signal code stays free of scattered lint exceptions.

/// Largest integer every `f32` represents exactly.
const EXACT_F32: f32 = 16_777_216.0;

/// A buffer length or sample count as `f32`.
#[allow(clippy::cast_precision_loss)] // Audio buffers here stay below 2^24 frames.
pub(crate) fn real(count: usize) -> f32 {
    debug_assert!(count < 1 << 24, "count {count} is not exact in f32");
    count as f32
}

/// The whole part of a non-negative value as an index.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to 0..=2^24 first.
pub(crate) fn index(value: f32) -> usize {
    value.clamp(0.0, EXACT_F32) as usize
}

/// A sample clock as `f64`. Clocks stay below 2^53 samples.
#[allow(clippy::cast_precision_loss)] // 2^53 samples is millennia of audio.
pub(crate) fn time(clock: i64) -> f64 {
    clock as f64
}

/// The sample at or before a fractional clock position.
#[allow(clippy::cast_possible_truncation)] // Clock positions stay far inside i64.
pub(crate) fn floor(position: f64) -> i64 {
    position.floor() as i64
}

/// Narrow a fractional offset that is already bounded by a grain length.
#[allow(clippy::cast_possible_truncation)] // Offsets span a few thousand samples.
pub(crate) fn narrow(value: f64) -> f32 {
    value as f32
}

/// A ring-buffer slot for a sample clock. `mask` is a power of two minus one.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Masked to the ring size.
pub(crate) fn slot(clock: i64, mask: usize) -> usize {
    (clock as usize) & mask
}

/// A rounded, non-negative sample distance.
#[allow(clippy::cast_possible_truncation)] // Periods and delays span a few thousand samples.
pub(crate) fn span(samples: f32) -> i64 {
    samples.round().max(0.0) as i64
}

/// A sample distance as `f32`.
#[allow(clippy::cast_precision_loss)] // Distances between pitch marks are a few thousand samples.
pub(crate) fn distance(samples: i64) -> f32 {
    samples as f32
}
