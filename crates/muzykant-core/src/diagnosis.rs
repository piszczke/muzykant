//! State of the instrument from one run: how far each key is and what stands out.

use crate::{Chorus, KeyIndex, Measurement, StringMap, TargetCurve, cents_between};

pub const OFFSET_TOLERANCE_CENTS: f64 = 2.0;
pub const SPREAD_TOLERANCE_CENTS: f64 = 1.0;
/// From here on fine tuning makes no sense before a rough pass.
pub const PITCH_RAISE_CENTS: f64 = 20.0;
/// About a semitone down: a technician should look at the instrument first.
pub const TECHNICIAN_CENTS: f64 = 80.0;

const WIDE_SPREAD_CENTS: f64 = 5.0;
const STANDS_OUT_CENTS: f64 = 10.0;
const ODD_B_FACTOR: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spread {
    OneString,
    Cents(f64),
    /// Strings look like one pitch; they may still differ by up to this much.
    Unresolved(f64),
}

impl Spread {
    pub fn of(chorus: &Chorus) -> Self {
        match chorus.spread_cents() {
            _ if chorus.sounding == 1 => Self::OneString,
            Some(c) => Self::Cents(c),
            None => Self::Unresolved(chorus.resolution_cents),
        }
    }
}

/// One rule for the diagnosis, the meter and the check of a finished key.
pub fn verdict(offset_cents: f64, spread: Spread) -> Verdict {
    if offset_cents.abs() > OFFSET_TOLERANCE_CENTS {
        return Verdict::OutOfTolerance;
    }
    match spread {
        Spread::Unresolved(limit) if limit > SPREAD_TOLERANCE_CENTS => Verdict::Unclear,
        Spread::Cents(c) if c > SPREAD_TOLERANCE_CENTS => Verdict::OutOfTolerance,
        _ => Verdict::InTolerance,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    InTolerance,
    OutOfTolerance,
    /// The offset is fine, but the strings are too close together to be told apart.
    Unclear,
}

/// What makes up the percentage (ADR 0004).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dominant {
    Offset,
    Spread,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyState {
    pub key: KeyIndex,
    pub strikes: usize,
    pub f1_hz: f64,
    pub b: Option<f64>,
    /// From the target curve.
    pub offset_cents: f64,
    pub spread: Spread,
}

impl KeyState {
    fn spread_cents(&self) -> Option<f64> {
        match self.spread {
            Spread::OneString => Some(0.0),
            Spread::Cents(c) => Some(c),
            Spread::Unresolved(_) => None,
        }
    }

    /// 0–100, where 1 is one cent. An unknown spread is left out, not taken as zero:
    /// see [`KeyState::verdict`].
    pub fn percent(&self) -> f64 {
        self.offset_cents.abs().max(self.spread_cents().unwrap_or(0.0)).min(100.0)
    }

    pub fn dominant(&self) -> Dominant {
        if self.spread_cents().is_some_and(|s| s > self.offset_cents.abs()) {
            Dominant::Spread
        } else {
            Dominant::Offset
        }
    }

    pub fn verdict(&self) -> Verdict {
        verdict(self.offset_cents, self.spread)
    }
}

/// Points at a key, never at a string: one microphone cannot tell which string it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Suspicion {
    WideSpread(f64),
    /// Off by this much from the keys around it.
    StandsOut(f64),
    /// Inharmonicity this many times that of the smoothed neighbours: wrong wire, rust or a kink.
    OddInharmonicity(f64),
    NoReading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    FineTuning,
    PitchRaiseFirst,
    CallTechnician,
}

#[derive(Clone, Debug)]
pub struct Diagnosis {
    pub curve: TargetCurve,
    /// Keys with a reading, lowest first.
    pub keys: Vec<KeyState>,
    pub suspects: Vec<(KeyIndex, Suspicion)>,
    pub median_offset_cents: f64,
    pub advice: Advice,
}

impl Diagnosis {
    /// Share of measured keys with this verdict, 0–100.
    pub fn share(&self, verdict: Verdict) -> f64 {
        let n = self.keys.iter().filter(|k| k.verdict() == verdict).count();
        100.0 * n as f64 / self.keys.len().max(1) as f64
    }
}

pub(crate) fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    (n > 0).then(|| (v[(n - 1) / 2] + v[n / 2]) / 2.0)
}

/// `strikes` are readings with all strings open, in any order. `None` when there are none.
pub fn diagnose(strikes: &[Measurement], map: &StringMap, a4_hz: f64) -> Option<Diagnosis> {
    let of = |key: KeyIndex| strikes.iter().filter(move |m| m.key == key);
    let mut b = [None; KeyIndex::COUNT];
    for key in KeyIndex::all() {
        b[key.slot()] = median(of(key).filter_map(|m| m.b).collect());
    }
    let curve = TargetCurve::from_measured(&b, map, a4_hz);
    let keys: Vec<KeyState> = map
        .keys
        .keys()
        .filter_map(|key| {
            let f1_hz = median(of(key).map(|m| m.f1_hz).collect())?;
            let seen = median(of(key).filter_map(|m| m.chorus.spread_cents()).collect());
            let limit = median(of(key).map(|m| m.chorus.resolution_cents).collect());
            let spread = match (seen, limit) {
                _ if of(key).all(|m| m.chorus.sounding == 1) => Spread::OneString,
                (Some(s), _) => Spread::Cents(s),
                (None, limit) => Spread::Unresolved(limit.unwrap_or(f64::INFINITY)),
            };
            Some(KeyState {
                key,
                strikes: of(key).count(),
                f1_hz,
                b: b[key.slot()],
                offset_cents: cents_between(f1_hz, curve.f1_hz(key)),
                spread,
            })
        })
        .collect();
    let median_offset_cents = median(keys.iter().map(|k| k.offset_cents).collect())?;
    let advice = match median_offset_cents {
        m if m < -TECHNICIAN_CENTS => Advice::CallTechnician,
        m if m.abs() > PITCH_RAISE_CENTS => Advice::PitchRaiseFirst,
        _ => Advice::FineTuning,
    };
    let suspects = suspects(&keys, map, &curve);
    Some(Diagnosis { curve, keys, suspects, median_offset_cents, advice })
}

fn suspects(keys: &[KeyState], map: &StringMap, curve: &TargetCurve) -> Vec<(KeyIndex, Suspicion)> {
    let mut found = Vec::new();
    for key in map.keys.keys() {
        let Some(i) = keys.iter().position(|k| k.key == key) else {
            found.push((key, Suspicion::NoReading));
            continue;
        };
        let k = &keys[i];
        if let Spread::Cents(c) = k.spread
            && c > WIDE_SPREAD_CENTS
        {
            found.push((key, Suspicion::WideSpread(c)));
        }
        let around = keys[i.saturating_sub(4)..(i + 5).min(keys.len())].iter();
        let others: Vec<f64> = around.filter(|o| o.key != key).map(|o| o.offset_cents).collect();
        if let Some(m) = median(others)
            && (k.offset_cents - m).abs() > STANDS_OUT_CENTS
        {
            found.push((key, Suspicion::StandsOut(k.offset_cents - m)));
        }
        if let Some(b) = k.b {
            let ratio = b / curve.b(key);
            if !(1.0 / ODD_B_FACTOR..=ODD_B_FACTOR).contains(&ratio) {
                found.push((key, Suspicion::OddInharmonicity(ratio)));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chorus, DSP_VERSION, inharmonicity::typical_b, shift_cents};

    /// A piano whose keys all lie `cents` from its own curve.
    fn piano(cents: f64, spread: Option<f64>) -> Vec<Measurement> {
        let curve = TargetCurve::typical(440.0);
        KeyIndex::all()
            .map(|key| {
                let f1_hz = shift_cents(curve.f1_hz(key), cents);
                let sounding = StringMap::default().strings(key);
                let pitches_hz = match spread {
                    Some(s) if sounding > 1 => {
                        vec![shift_cents(f1_hz, -s / 2.0), shift_cents(f1_hz, s / 2.0)]
                    }
                    _ => Vec::new(),
                };
                Measurement {
                    key,
                    f1_hz,
                    b: Some(typical_b(key)),
                    uncertainty_cents: 0.1,
                    confidence: 0.9,
                    partials: Vec::new(),
                    chorus: Chorus { sounding, pitches_hz, resolution_cents: 2.0 },
                    dsp_version: DSP_VERSION,
                }
            })
            .collect()
    }

    fn run(strikes: &[Measurement]) -> Diagnosis {
        diagnose(strikes, &StringMap::default(), 440.0).unwrap()
    }

    #[test]
    fn keys_the_piano_does_not_have_are_not_missing() {
        let mut map = StringMap::default();
        map.keys = crate::KeyRange::COMMON[1];
        let all = piano(0.5, None);
        assert!(diagnose(&all[..85], &map, 440.0).unwrap().suspects.is_empty());
        assert_eq!(run(&all[..85]).suspects.len(), 3);
    }

    #[test]
    fn tuned_piano_has_no_suspects_but_merged_strings_stay_unclear() {
        let d = run(&piano(0.5, None));
        assert!(d.suspects.is_empty(), "{:?}", d.suspects);
        assert_eq!(d.advice, Advice::FineTuning);
        // 14 bass keys have one string; nobody can vouch for the unisons of the rest.
        assert!((d.share(Verdict::InTolerance) - 100.0 * 14.0 / 88.0).abs() < 1e-9);
        assert_eq!(d.share(Verdict::OutOfTolerance), 0.0);
    }

    #[test]
    fn percent_is_the_larger_part_and_stops_at_100() {
        let d = run(&piano(-3.0, Some(8.0)));
        let a4 = d.keys.iter().find(|k| k.key == KeyIndex::A4).unwrap();
        assert!((a4.percent() - 8.0).abs() < 1e-6);
        assert_eq!(a4.dominant(), Dominant::Spread);
        assert_eq!(run(&piano(-150.0, None)).keys[0].percent(), 100.0);
    }

    #[test]
    fn low_piano_needs_more_than_fine_tuning() {
        assert_eq!(run(&piano(-30.0, None)).advice, Advice::PitchRaiseFirst);
        assert_eq!(run(&piano(-100.0, None)).advice, Advice::CallTechnician);
        assert!(diagnose(&[], &StringMap::default(), 440.0).is_none());
    }

    #[test]
    fn odd_keys_are_named_with_a_reason() {
        let mut s = piano(-8.0, None);
        s[59].f1_hz = shift_cents(s[59].f1_hz, 25.0);
        s[29].b = s[29].b.map(|b| b * 5.0);
        s.remove(3);
        let found = run(&s).suspects;
        let what: Vec<_> = found.iter().map(|(k, _)| k.get()).collect();
        assert_eq!(what, [4, 30, 60], "{found:?}");
        assert_eq!(found[0].1, Suspicion::NoReading);
        assert!(matches!(found[1].1, Suspicion::OddInharmonicity(r) if r > 3.0));
        assert!(matches!(found[2].1, Suspicion::StandsOut(c) if (c - 25.0).abs() < 1.0));
    }
}
