//! Whole recordings of the test protocol (knowledge base, 12.1), rebuilt from synthesis.
#![allow(clippy::unwrap_used)]

use muzykant_core::{
    KeyIndex, StringMap, cents_between,
    sequence::{Plan, Sequence, analyze},
    shift_cents,
};
use muzykant_synth::{Environment, Note, equal_tempered_hz, render, typical_b};

const FS: f64 = 48e3;
const SHORT: [u8; 10] = [1, 4, 16, 25, 37, 49, 61, 73, 82, 88];

fn plan(keys: impl IntoIterator<Item = u8>, strikes_per_key: usize) -> Plan {
    Plan {
        keys: keys.into_iter().map(|k| KeyIndex::new(k).unwrap()).collect(),
        strikes_per_key,
        a4_hz: 440.0,
        map: StringMap::default(),
        single_strings: true,
    }
}

/// Each strike is rendered apart and damped after `held` seconds, like a released key.
fn recording(silence: f64, strikes: &[(u8, f64)], b: impl Fn(u8) -> f64, held: f64) -> Vec<f32> {
    let mut x = render(&[], silence, &Environment { seed: 99, ..env() });
    for (i, (key, cents)) in strikes.iter().enumerate() {
        let f = shift_cents(equal_tempered_hz(*key, 440.0), *cents);
        let note = Note::single(*key, f, b(*key));
        x.extend(render(&[note], held, &Environment { seed: i as u64, ..env() }));
        x.extend(render(&[], 0.4, &Environment { seed: 500 + i as u64, ..env() }));
    }
    x
}

fn env() -> Environment {
    Environment { snr_db: Some(35.0), mic_low_cut_hz: 100.0, ..Default::default() }
}

fn keys(s: &Sequence) -> Vec<Option<u8>> {
    s.strikes.iter().map(|s| s.reading.as_ref().map(|m| m.key.get())).collect()
}

#[test]
fn short_set_is_matched_and_noise_is_reported() {
    let strikes: Vec<_> = SHORT.iter().flat_map(|k| [(*k, -8.0); 3]).collect();
    let got = analyze(&recording(2.0, &strikes, typical_b, 1.6), FS, &plan(SHORT, 3));
    assert_eq!(keys(&got), strikes.iter().map(|s| Some(s.0)).collect::<Vec<_>>());
    for m in got.strikes.iter().filter_map(|s| s.reading.as_ref()) {
        let off = cents_between(m.f1_hz, m.key.equal_tempered_hz(440.0));
        assert!((off + 8.0).abs() < 0.5, "{:?}: {off}", m.key);
    }
    let noise = got.noise_db.unwrap();
    assert!((-80.0..-20.0).contains(&noise), "{noise}");
}

/// A piano 40 cents flat with two keys skipped must not shift the rest by a semitone.
#[test]
fn chromatic_run_survives_missing_keys() {
    let played: Vec<_> =
        (30..=60u8).filter(|k| ![38, 51].contains(k)).map(|k| (k, -40.0)).collect();
    let got = analyze(&recording(0.3, &played, typical_b, 1.2), FS, &plan(30..=60, 1));
    assert_eq!(keys(&got), played.iter().map(|s| Some(s.0)).collect::<Vec<_>>());
    assert!(got.noise_db.is_none(), "0.3 s is not enough silence");
}

/// Phase 1: a synthesizer has no inharmonicity at all.
#[test]
fn harmonic_tones_read_correctly_on_every_key() {
    let played: Vec<_> = (1..=88u8).map(|k| (k, 0.0)).collect();
    let got = analyze(&recording(1.5, &played, |_| 0.0, 1.2), FS, &plan(1..=88, 1));
    let bad: Vec<_> = got
        .strikes
        .iter()
        .zip(1..=88u8)
        .filter_map(|(s, k)| {
            let Some(m) = &s.reading else { return Some(format!("{k}: no reading")) };
            let off = cents_between(m.f1_hz, equal_tempered_hz(k, 440.0));
            (m.key.get() != k || off.abs() > 0.3).then(|| format!("{k}: {:?} {off:+.2}", m.key))
        })
        .collect();
    assert_eq!(got.strikes.len(), 88);
    assert!(bad.is_empty(), "{} keys failed:\n{}", bad.len(), bad.join("\n"));
}
