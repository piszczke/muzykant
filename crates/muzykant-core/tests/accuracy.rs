//! Accuracy gate: every key, random detuning and B, laptop microphone, 20 dB SNR.
#![allow(clippy::unwrap_used)]

use muzykant_core::{Analyzer, KeyIndex, Request, cents_between, shift_cents};
use muzykant_synth::{Environment, Note, Rng, render, typical_b};
use std::sync::{
    Mutex,
    atomic::{AtomicU8, Ordering},
};

const TRIALS: u64 = 40;
const LIMIT_CENTS: f64 = 0.3;

fn errors(key: KeyIndex) -> (Vec<f64>, usize) {
    let mut analyzer = Analyzer::default();
    let (mut errors, mut rejected) = (Vec::new(), 0);
    for trial in 0..TRIALS {
        let seed = u64::from(key.get()) * 1000 + trial;
        let mut rng = Rng::new(seed ^ 0xACC);
        let f1 = shift_cents(key.equal_tempered_hz(440.0), rng.range(-60.0, 30.0));
        let b = typical_b(key.get()) * rng.range(0.6, 1.8);
        let env = Environment { seed, ..Default::default() };
        let x = render(&[Note::single(key.get(), f1, b)], 1.1, &env);
        match analyzer.measure(&x[4800..], 48e3, &Request::new(key, 440.0, 1)) {
            Ok(m) => errors.push(cents_between(m.f1_hz, f1).abs()),
            Err(_) => rejected += 1,
        }
    }
    errors.sort_by(f64::total_cmp);
    (errors, rejected)
}

#[test]
fn accuracy() {
    let next = AtomicU8::new(1);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            s.spawn(|| {
                while let Some(key) = KeyIndex::new(next.fetch_add(1, Ordering::Relaxed)) {
                    let r = errors(key);
                    results.lock().unwrap().push((key.get(), r));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|r| r.0);
    let p95 = |v: &[f64]| v.get((v.len() * 95).div_ceil(100).saturating_sub(1)).copied();
    let mut all = Vec::new();
    let (mut rejected, mut bad) = (0, Vec::new());
    for (key, (e, r)) in &results {
        let p = p95(e).unwrap_or(f64::INFINITY);
        if p >= LIMIT_CENTS || *r > 0 {
            println!("key {key:2}  p95 {p:.3} c  rejected {r}");
        }
        if p >= LIMIT_CENTS {
            bad.push(*key);
        }
        rejected += r;
        all.extend(e);
    }
    all.sort_by(f64::total_cmp);
    println!("all keys p95 {:.3} c, rejected {rejected}/{}", p95(&all).unwrap(), 88 * TRIALS);
    assert!(bad.is_empty(), "p95 over {LIMIT_CENTS} c on keys {bad:?}");
    assert!(rejected * 100 <= 88 * TRIALS as usize, "{rejected} clean strikes rejected");
}
