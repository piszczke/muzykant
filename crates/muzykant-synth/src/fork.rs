//! A tuning fork: one tone that fades evenly.

use crate::Rng;
use std::f64::consts::TAU;

/// A fork struck at `start_s` and heard over white noise of `noise` RMS.
pub fn fork(
    hz: f64,
    fade_db_per_s: f64,
    start_s: f64,
    duration_s: f64,
    noise: f64,
    fs: u32,
) -> Vec<f32> {
    let fs = f64::from(fs);
    let mut rng = Rng::new(5);
    (0..(duration_s * fs) as usize)
        .map(|i| {
            let s = i as f64 / fs - start_s;
            let fork = if s < 0.0 {
                0.0
            } else {
                // The clang of the strike, over two octaves higher, gone in a moment.
                let clang = 0.3 * (-s * 12.0).exp() * (TAU * hz * 6.27 * s).sin();
                let fade = 10f64.powf(-fade_db_per_s * s / 20.0);
                (s / 0.003).min(1.0) * (0.1 * fade * (TAU * hz * s).sin() + 0.1 * clang)
            };
            (fork + noise * rng.normal()) as f32
        })
        .collect()
}
