use crate::{Environment, Note, Rng, equal_tempered_hz, render, typical_b};

/// A whole out-of-tune piano whose every string is known and can be turned.
#[derive(Clone, Debug)]
pub struct VirtualPiano {
    /// First partial of every string, per key, left to right.
    strings_hz: Vec<Vec<f64>>,
    b: Vec<f64>,
    pub snr_db: f64,
    strikes: u64,
}

impl VirtualPiano {
    /// Uneven by a dozen cents, choruses apart by a few; the same seed gives the same piano.
    pub fn out_of_tune(seed: u64, a4_hz: f64) -> Self {
        let mut rng = Rng::new(seed);
        let (p1, p2) = (rng.uniform() * 6.0, rng.uniform() * 6.0);
        let strings_hz = (1..=88u8)
            .map(|key| {
                let x = f64::from(key);
                let drift = -6.0 + 9.0 * (x * 0.21 + p1).sin() * (x * 0.043 + p2).cos();
                let count = match key {
                    ..15 => 1,
                    15..37 => 2,
                    _ => 3,
                };
                (0..count)
                    .map(|_| {
                        let cents = drift + 2.5 * rng.normal().clamp(-2.0, 2.0);
                        equal_tempered_hz(key, a4_hz) * (cents / 1200.0).exp2()
                    })
                    .collect()
            })
            .collect();
        let b = (1..=88).map(|k| typical_b(k) * (0.1 * rng.normal()).exp()).collect();
        Self { strings_hz, b, snr_db: 35.0, strikes: seed }
    }

    pub fn strings_hz(&self, key: u8) -> &[f64] {
        &self.strings_hz[usize::from(key) - 1]
    }

    pub fn b(&self, key: u8) -> f64 {
        self.b[usize::from(key) - 1]
    }

    /// Turns the pin of one string (0 = leftmost).
    pub fn turn(&mut self, key: u8, string: usize, cents: f64) {
        if let Some(f) = self.strings_hz[usize::from(key) - 1].get_mut(string) {
            *f *= (cents / 1200.0).exp2();
        }
    }

    /// One strike with a short silence before it. `open` tells which strings are not muted.
    pub fn strike(&mut self, key: u8, open: [bool; 3], seconds: f64, rate: u32) -> Vec<f32> {
        self.strikes += 1;
        let strings_hz =
            self.strings_hz(key).iter().zip(open).filter(|(_, o)| *o).map(|(f, _)| *f).collect();
        let note = Note { strings_hz, start_s: 0.15, ..Note::single(key, 0.0, self.b(key)) };
        let env = Environment {
            sample_rate: rate,
            snr_db: Some(self.snr_db),
            mic_low_cut_hz: 150.0,
            seed: self.strikes,
        };
        render(&[note], seconds, &env)
    }
}
