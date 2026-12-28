//! A recording of many keys played from low to high: finds the strikes and works out
//! which key each one was.

use crate::{
    Analyzer, KeyIndex, Measurement, Rejection, Request, StringMap,
    measure::{LONGEST_WINDOW_S, SEARCH_CENTS},
    stream::{ATTACK_S, find_strikes, high_pass},
};

/// What was meant to be played.
#[derive(Clone, Debug)]
pub struct Plan {
    /// Ascending.
    pub keys: Vec<KeyIndex>,
    pub strikes_per_key: usize,
    pub a4_hz: f64,
    pub map: StringMap,
    /// All strings but one are muted.
    pub single_strings: bool,
}

#[derive(Clone, Debug)]
pub struct Strike {
    pub start_s: f64,
    /// `None` when the strike fits no key of the plan.
    pub reading: Option<Measurement>,
}

#[derive(Clone, Debug)]
pub struct Sequence {
    pub strikes: Vec<Strike>,
    /// Level of the silence before the first strike, dBFS; `None` when there was too little.
    pub noise_db: Option<f64>,
}

/// Shorter silence says little about the room.
const MIN_SILENCE_S: f64 = 1.0;
/// Left out before the first strike, so that its onset does not count as noise.
const GUARD_S: f64 = 0.2;

/// How far strikes may slip against the plan before anything looks missing.
const SPARE_SLOTS: usize = 6;

/// Strikes must follow the order of the plan. Some may be missing or unreadable: every
/// strike is measured against the keys around its place, and the best ascending assignment wins.
pub fn analyze(samples: &[f32], sample_rate: f64, plan: &Plan) -> Sequence {
    let x = high_pass(samples, sample_rate);
    let mut starts = find_strikes(samples, sample_rate);
    let at = |s: f64| (s * sample_rate) as usize;

    let mut analyzer = Analyzer::default();
    // Strike number i should be slot number i, give or take what is missing or extra.
    let slack = SPARE_SLOTS + starts.len().abs_diff(plan.keys.len() * plan.strikes_per_key);
    let mut readings: Vec<Vec<Option<Measurement>>> = starts
        .iter()
        .enumerate()
        .map(|(i, start)| {
            let end = starts.get(i + 1).copied().unwrap_or(x.len());
            let from = (start + at(ATTACK_S)).min(end);
            let tone = &x[from..end.min(from + at(LONGEST_WINDOW_S))];
            plan.keys
                .iter()
                .enumerate()
                .map(|(k, key)| {
                    let first = k * plan.strikes_per_key;
                    if first > i + slack || first + plan.strikes_per_key + slack <= i {
                        return None;
                    }
                    let sounding = if plan.single_strings { 1 } else { plan.map.strings(*key) };
                    let request = Request::new(*key, plan.a4_hz, sounding);
                    let r: Result<_, Rejection> = analyzer.measure(tone, sample_rate, &request);
                    r.ok()
                })
                .collect()
        })
        .collect();
    // The first thing heard may be just the room, not a strike.
    if starts.first() == Some(&0) && readings[0].iter().all(Option::is_none) {
        starts.remove(0);
        readings.remove(0);
    }
    let quiet = starts.first().copied().unwrap_or(x.len()).saturating_sub(at(GUARD_S));
    let skip = at(0.1).min(quiet);
    let noise_db = (quiet >= at(MIN_SILENCE_S)).then(|| level_db(&x[skip..quiet]));

    let chosen = assign(&readings, plan);
    let strikes = starts
        .iter()
        .zip(&mut readings)
        .zip(chosen)
        .map(|((start, row), key)| Strike {
            start_s: *start as f64 / sample_rate,
            reading: key.and_then(|k| row[k].take()),
        })
        .collect();
    Sequence { strikes, noise_db }
}

fn level_db(x: &[f32]) -> f64 {
    let power = x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64;
    10.0 * (power + 1e-12).log10()
}

/// Best ascending assignment of strikes to keys, each key used at most
/// `strikes_per_key` times. Slots are keys repeated that many times.
fn assign(readings: &[Vec<Option<Measurement>>], plan: &Plan) -> Vec<Option<usize>> {
    let slots = plan.keys.len() * plan.strikes_per_key;
    // Neighbouring keys lie within the search range too, so distance has to count.
    let value = |strike: usize, slot: usize| -> Option<f64> {
        let key = slot / plan.strikes_per_key;
        let m = readings[strike][key].as_ref()?;
        let expected = m.key.equal_tempered_hz(plan.a4_hz);
        let off = crate::cents_between(m.f1_hz, expected).abs() / SEARCH_CENTS;
        Some(1.0 + m.confidence - 1.2 * off.min(1.0))
    };
    // best[i][j]: value of the first i strikes using the first j slots.
    let mut best = vec![vec![0.0f64; slots + 1]; readings.len() + 1];
    for i in 1..=readings.len() {
        for j in 1..=slots {
            let skip = best[i - 1][j].max(best[i][j - 1]);
            let take = value(i - 1, j - 1).map_or(f64::MIN, |v| best[i - 1][j - 1] + v);
            best[i][j] = skip.max(take);
        }
    }
    let mut chosen = vec![None; readings.len()];
    let (mut i, mut j) = (readings.len(), slots);
    while i > 0 && j > 0 {
        if best[i][j] == best[i][j - 1] {
            j -= 1;
        } else if best[i][j] == best[i - 1][j] {
            i -= 1;
        } else {
            chosen[i - 1] = Some((j - 1) / plan.strikes_per_key);
            i -= 1;
            j -= 1;
        }
    }
    chosen
}
