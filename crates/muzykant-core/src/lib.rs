//! Piano tuning core. Pure functions over samples: no I/O, clocks, threads or GUI.

pub mod curve;
pub mod diagnosis;
pub mod display;
pub mod drift;
pub mod heard;
pub mod inharmonicity;
pub mod job;
pub mod measure;
pub mod mic;
pub mod sequence;
mod spectrum;
pub mod stream;
pub mod tuning;
pub mod units;

pub use curve::{CURVE_VERSION, TargetCurve};
pub use measure::{Analyzer, Chorus, Measurement, Partial, Rejection, Request};
pub use stream::{Meter, MeterEvent};
pub use units::{KeyIndex, KeyRange, StringIndex, StringMap, cents_between, shift_cents};

/// Bumped whenever the same samples can give a different result.
pub const DSP_VERSION: u32 = 3;
