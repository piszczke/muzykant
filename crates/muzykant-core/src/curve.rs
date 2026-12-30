//! Target curve for one particular instrument (Rigaud, David, Daudet 2013).

use crate::{
    KeyIndex, StringMap, cents_between,
    inharmonicity::{partial_from_first, typical_b},
    shift_cents,
};
use serde::{Deserialize, Serialize};

/// Bumped whenever the same measurements give a different curve.
pub const CURVE_VERSION: u32 = 1;

/// Even the ends of a small piano stay well within this distance from equal temperament.
/// A curve that goes further would pull strings towards another note.
const MAX_STRETCH_CENTS: f64 = 100.0;

/// What every key is tuned to. The only legal source of tuning targets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawCurve")]
pub struct TargetCurve {
    pub version: u32,
    pub a4_hz: f64,
    /// Keys whose B was measured; 0 means a generic curve for no instrument in particular.
    pub measured_keys: usize,
    /// First-partial target of each key.
    f1_hz: Vec<f64>,
    /// Smoothed inharmonicity of each key.
    b: Vec<f64>,
}

/// As stored, before anyone has looked whether it makes sense.
#[derive(Deserialize)]
struct RawCurve {
    version: u32,
    a4_hz: f64,
    measured_keys: usize,
    f1_hz: Vec<f64>,
    b: Vec<f64>,
}

impl TryFrom<RawCurve> for TargetCurve {
    type Error = &'static str;
    fn try_from(r: RawCurve) -> Result<Self, Self::Error> {
        let RawCurve { version, a4_hz, measured_keys, f1_hz, b } = r;
        let curve = Self { version, a4_hz, measured_keys, f1_hz, b };
        curve.is_plausible().then_some(curve).ok_or("damaged target curve")
    }
}

impl TargetCurve {
    /// Whether it is safe to tune to.
    pub fn is_plausible(&self) -> bool {
        let near = |k: KeyIndex| {
            let hz = self.f1_hz(k);
            hz > 0.0
                && cents_between(hz, k.equal_tempered_hz(self.a4_hz)).abs() <= MAX_STRETCH_CENTS
        };
        (380.0..=480.0).contains(&self.a4_hz)
            && self.f1_hz.len() == KeyIndex::COUNT
            && self.b.len() == KeyIndex::COUNT
            && self.b.iter().all(|b| (0.0..=0.2).contains(b))
            && KeyIndex::all().all(near)
    }

    /// Curve of a typical piano, for use before the first run.
    pub fn typical(a4_hz: f64) -> Self {
        Self::from_measured(&[None; KeyIndex::COUNT], &StringMap::default(), a4_hz)
    }

    /// Builds the curve from measured inharmonicity; gaps are filled from neighbours.
    pub fn from_measured(
        measured: &[Option<f64>; KeyIndex::COUNT],
        map: &StringMap,
        a4_hz: f64,
    ) -> Self {
        let b = smooth_b(measured, map);
        let slot = |key: usize| b[key - 1];
        // Excess of the octave key -> key + 12 over 1200 cents, for first partials.
        let stretch = |key: usize| {
            let r2 = octave_type(key as f64 + 20.0).powi(2);
            let (lo, hi) = (slot(key), slot(key + 12));
            let f0 = ((1.0 + 4.0 * r2 * lo) / (1.0 + r2 * hi)).sqrt();
            1200.0 * (f0 * ((1.0 + hi) / (1.0 + lo)).sqrt()).log2()
        };
        let a4 = usize::from(KeyIndex::A4.get());
        let mut dev = [0.0f64; KeyIndex::COUNT + 1];
        for key in a4 + 1..=KeyIndex::COUNT {
            dev[key] = dev[key - 1] + stretch(key - 12) / 12.0;
        }
        for key in (1..a4).rev() {
            dev[key] = dev[key + 1] - stretch(key) / 12.0;
        }
        let f1_hz = KeyIndex::all()
            .map(|k| shift_cents(k.equal_tempered_hz(a4_hz), dev[usize::from(k.get())]))
            .collect();
        Self {
            version: CURVE_VERSION,
            a4_hz,
            measured_keys: measured.iter().flatten().count(),
            f1_hz,
            b,
        }
    }

    pub fn f1_hz(&self, key: KeyIndex) -> f64 {
        self.f1_hz[key.slot()]
    }

    pub fn b(&self, key: KeyIndex) -> f64 {
        self.b[key.slot()]
    }

    /// Target of partial `n`.
    pub fn partial_hz(&self, key: KeyIndex, n: u32) -> f64 {
        partial_from_first(self.f1_hz(key), self.b(key), n)
    }

    /// Signed distance of a measured first partial from the target.
    pub fn offset_cents(&self, key: KeyIndex, f1_hz: f64) -> f64 {
        cents_between(f1_hz, self.f1_hz(key))
    }
}

/// Which partials of an octave are matched: 2rho of the lower with rho of the upper.
fn octave_type(midi: f64) -> f64 {
    1.75 * (1.0 - erf((midi - 60.0) / 25.0)) + 1.0
}

/// Abramowitz and Stegun 7.1.26, error below 1.5e-7.
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    (1.0 - poly * (-x * x).exp()).copysign(x)
}

/// Smooths log B against the typical curve, separately for wound and plain strings,
/// because B jumps where the wire changes.
fn smooth_b(measured: &[Option<f64>; KeyIndex::COUNT], map: &StringMap) -> Vec<f64> {
    const NEIGHBOURS: usize = 9;
    let residuals = |wound: bool| -> Vec<(f64, f64)> {
        KeyIndex::all()
            .filter(|k| map.is_wound(*k) == wound)
            .filter_map(|k| {
                let b = measured[k.slot()].filter(|b| *b > 1e-6 && *b < 0.1)?;
                Some((f64::from(k.get()), (b / typical_b(k)).ln()))
            })
            .collect()
    };
    let sections = [residuals(false), residuals(true)];
    KeyIndex::all()
        .map(|key| {
            let x = f64::from(key.get());
            let mut near = sections[usize::from(map.is_wound(key))].clone();
            near.sort_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()));
            near.truncate(NEIGHBOURS);
            if near.is_empty() {
                return typical_b(key);
            }
            // Median first, then a mean of whatever lies near it: one wild B changes nothing.
            let mut sorted: Vec<f64> = near.iter().map(|n| n.1).collect();
            sorted.sort_by(f64::total_cmp);
            let median = sorted[sorted.len() / 2];
            let reach = (near[near.len() - 1].0 - x).abs() + 1.0;
            let (mut sum, mut weight) = (0.0, 0.0);
            for (k, r) in near {
                let distance = 1.0 - ((k - x).abs() / reach).powi(3);
                let w = distance.powi(3) * (-((r - median) / 0.4).powi(2)).exp();
                sum += w * r;
                weight += w;
            }
            typical_b(key) * if weight > 1e-6 { (sum / weight).exp() } else { median.exp() }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deviation(c: &TargetCurve, key: u8) -> f64 {
        let k = KeyIndex::new(key).unwrap();
        cents_between(c.f1_hz(k), k.equal_tempered_hz(c.a4_hz))
    }

    /// Reference values printed by `lab/physics.py` ("dobry fortepian").
    #[test]
    fn typical_curve_matches_the_python_prototype() {
        let c = TargetCurve::typical(440.0);
        for (key, cents) in REFERENCE {
            assert!((deviation(&c, key) - cents).abs() < 0.06, "{key}: {}", deviation(&c, key));
        }
    }
    const REFERENCE: [(u8, f64); 5] = [(1, -12.9), (13, -7.2), (37, -2.9), (61, 3.0), (88, 25.8)];

    #[test]
    fn curves_of_real_pianos_are_plausible_and_absurd_ones_are_not() {
        for a4_hz in [380.0, 415.0, 440.0, 480.0] {
            for factor in [0.3, 1.0, 3.0] {
                let b = std::array::from_fn(|i| {
                    KeyIndex::new(i as u8 + 1).map(|k| typical_b(k) * factor)
                });
                let c = TargetCurve::from_measured(&b, &StringMap::default(), a4_hz);
                assert!(c.is_plausible(), "{a4_hz} {factor}");
            }
        }
        let absurd = [Some(0.09); KeyIndex::COUNT];
        assert!(!TargetCurve::from_measured(&absurd, &StringMap::default(), 440.0).is_plausible());
    }

    #[test]
    fn a4_is_exact_and_the_curve_rises() {
        let c = TargetCurve::typical(442.0);
        assert_eq!(c.f1_hz(KeyIndex::A4), 442.0);
        assert!(c.f1_hz.windows(2).all(|w| w[1] > w[0]));
        assert!(deviation(&c, 1) < -5.0 && deviation(&c, 88) > 10.0);
    }

    #[test]
    fn gaps_and_one_wild_value_barely_move_the_curve() {
        let map = StringMap::default();
        let mut b = [None; KeyIndex::COUNT];
        for k in KeyIndex::all().filter(|k| k.get() < 64) {
            b[k.slot()] = Some(typical_b(k) * 1.5);
        }
        let full = TargetCurve::from_measured(&b, &map, 440.0);
        for i in (0..64).step_by(3) {
            b[i] = None;
        }
        b[40] = b[40].map(|v| v * 8.0);
        let holes = TargetCurve::from_measured(&b, &map, 440.0);
        for k in KeyIndex::all() {
            let d = cents_between(holes.f1_hz(k), full.f1_hz(k));
            assert!(d.abs() < 0.2, "{k:?}: {d}");
        }
        assert_eq!(full.measured_keys, 63);
    }
}
