//! High-speed horizontal & vertical scrolling screenshot stitching engine.

pub mod blender;
pub mod encoder;
pub mod frame;
pub mod matcher;
pub mod session;
mod translation;

#[cfg(feature = "android")]
pub mod jni_bridge;

pub use frame::{CropInsets, RgbImage};
pub use matcher::{Direction, MatchOutcome};
pub use session::{FinishResult, PushReport, PushStatus, StitchSession};
