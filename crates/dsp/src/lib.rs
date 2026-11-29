//! `VoxForge` DSP core: voices, the live voice transformer and its effects.
//!
//! The studio and the command line both call [`Vocoder::process_block`], so
//! live and file processing share one code path.

pub mod dsp;
pub mod error;
mod fx;
mod num;
pub mod param;
mod pitch;
pub mod preset;
mod psola;
pub mod render;
mod spectral;
pub mod wav;

pub use dsp::{Input, PlayedKeys, Vocoder, POLYPHONY, RATES};
pub use error::{validate, DspError};
pub use param::Param;
pub use preset::Preset;
