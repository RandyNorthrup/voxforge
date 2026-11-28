//! `VoxForge` DSP core: presets and channel vocoder processing.
//!
//! Both the GUI and CLI binaries call [`Vocoder::process_block`] so live
//! and file processing share one code path.

pub mod dsp;
pub mod error;
pub mod preset;

pub use dsp::Vocoder;
pub use error::{validate, DspError};
pub use preset::Preset;
