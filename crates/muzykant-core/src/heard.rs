//! Which key is sounding, out of all of them. A rough guess for the picture: it says nothing
//! about tuning, and nothing is ever saved from it.

use crate::{
    KeyIndex,
    inharmonicity::{partial_from_first, typical_b},
    shift_cents,
};

const MAX_HZ: f64 = 9_000.0;
const PARTIALS: u32 = 14;
/// The piano may be this far out of tune before a key is taken for its neighbour.
const OFFSETS_CENTS: [f64; 9] = [-48.0, -36.0, -24.0, -12.0, 0.0, 12.0, 24.0, 36.0, 48.0];
/// Rows a new key has to last before it is believed.
const PATIENCE: u32 = 2;
/// How far a partial has to rise above the noise to count, and to count in full.
const RISE_DB: (f32, f32) = (12.0, 42.0);
/// Quieter than this next to the loudest peak is leakage of the window, not a partial.
const LEAKAGE_DB: f32 = 45.0;
const SILENCE_DB: f32 = -72.0;
const MIN_SCORE: f32 = 0.55;

struct Bins {
    lo: usize,
    hi: usize,
}

struct Tooth {
    weight: f32,
    on: Bins,
    /// Places where a lower note would have partials and this one has none.
    between: [Bins; 4],
}

struct Comb {
    key: KeyIndex,
    teeth: Vec<Tooth>,
}

pub struct Listener {
    combs: Vec<Comb>,
    /// Borders of the bands in which the noise is estimated.
    bands: Vec<usize>,
    levels: Vec<f32>,
    now: Option<KeyIndex>,
    next: Option<KeyIndex>,
    rows: u32,
}

impl Listener {
    /// `bin_hz` is the distance between the magnitudes given to [`Self::hear`].
    pub fn new(bin_hz: f64, a4_hz: f64) -> Self {
        let bin = |hz: f64| (hz / bin_hz) as usize;
        let around = |hz: f64, cents: f64| Bins {
            lo: bin(shift_cents(hz, -cents)),
            hi: bin(shift_cents(hz, cents)) + 1,
        };
        let mut combs = Vec::new();
        for key in KeyIndex::all() {
            let b = typical_b(key);
            for cents in OFFSETS_CENTS {
                let f1 = shift_cents(key.equal_tempered_hz(a4_hz), cents);
                let hz = |n: f64| {
                    let below = n.floor().max(1.0);
                    let of = |n: f64| partial_from_first(f1, b, n as u32);
                    if n < 1.0 {
                        f1 * n
                    } else {
                        of(below) + (n - below) * (of(below + 1.0) - of(below))
                    }
                };
                let teeth = (1..=PARTIALS)
                    .take_while(|n| *n == 1 || hz(f64::from(*n)) < MAX_HZ)
                    .map(|n| {
                        let n = f64::from(n);
                        Tooth {
                            weight: 0.88f32.powi(n as i32 - 1),
                            on: around(hz(n), 7.0),
                            between: [1.0 / 2.0, 1.0 / 3.0, 2.0 / 3.0, 1.0 / 4.0]
                                .map(|part| around(hz(n - part), 3.0)),
                        }
                    })
                    .collect();
                combs.push(Comb { key, teeth });
            }
        }
        let mut bands = vec![bin(25.0)];
        while bands.last().is_some_and(|b| *b < bin(MAX_HZ * 1.05)) {
            let last = bands.last().copied().unwrap_or(1).max(1);
            bands.push((last as f64 * 1.6) as usize + 8);
        }
        Self { combs, bands, levels: Vec::new(), now: None, next: None, rows: 0 }
    }

    /// Takes magnitudes in dBFS and returns the key that has been sounding for a few rows.
    pub fn hear(&mut self, db: &[f32]) -> Option<KeyIndex> {
        let found = self.guess(db);
        if found == self.now {
            self.rows = 0;
        } else if found == self.next {
            self.rows += 1;
        } else {
            (self.next, self.rows) = (found, 1);
        }
        if self.rows >= PATIENCE {
            (self.now, self.rows) = (self.next, 0);
        }
        self.now
    }

    fn guess(&mut self, db: &[f32]) -> Option<KeyIndex> {
        let first = self.bands.first().copied()?.min(db.len());
        let peak = db[first..].iter().copied().fold(f32::MIN, f32::max);
        if peak < SILENCE_DB {
            return None;
        }
        self.levels.clear();
        self.levels.resize(db.len(), 0.0);
        let mut sorted = Vec::new();
        for w in self.bands.windows(2) {
            let (lo, hi) = (w[0].min(db.len()), w[1].min(db.len()));
            if lo == hi {
                break;
            }
            sorted.clear();
            sorted.extend_from_slice(&db[lo..hi]);
            let at = sorted.len() * 3 / 10;
            let floor = *sorted.select_nth_unstable_by(at, f32::total_cmp).1;
            let floor = floor.max(peak - LEAKAGE_DB - RISE_DB.0);
            for (level, v) in self.levels[lo..hi].iter_mut().zip(&db[lo..hi]) {
                *level = ((v - floor - RISE_DB.0) / (RISE_DB.1 - RISE_DB.0)).clamp(0.0, 1.0);
            }
        }
        let levels = &self.levels;
        let top = |b: &Bins| {
            let hi = b.hi.min(levels.len() - 1);
            levels[b.lo.min(hi)..=hi].iter().copied().fold(0.0, f32::max)
        };
        let score = |c: &Comb| -> f32 {
            c.teeth
                .iter()
                .map(|t| {
                    let wrong = t.between.iter().map(top).fold(0.0, f32::max);
                    t.weight * (top(&t.on) - wrong)
                })
                .sum()
        };
        let (key, best) =
            self.combs.iter().map(|c| (c.key, score(c))).max_by(|a, b| a.1.total_cmp(&b.1))?;
        (best > MIN_SCORE).then_some(key)
    }
}
