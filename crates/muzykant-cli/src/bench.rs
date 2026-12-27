use muzykant_core::{Analyzer, KeyIndex, Request, StringMap, cents_between, shift_cents};
use muzykant_synth::{Environment, Note, Rng, render, typical_b};
use std::time::Instant;

const TRIALS: u64 = 12;

/// Quick look at error and speed. The binding check is the `accuracy` test in the core.
pub fn run() {
    let mut analyzer = Analyzer::default();
    let map = StringMap::default();
    println!("klawisz   p95 [c]   odrzucone   1 struna [ms]   chór [ms]");
    for key in KeyIndex::all().step_by(8) {
        let (mut errors, mut rejected) = (Vec::new(), 0);
        let (mut single_ms, mut chorus_ms) = (0.0, 0.0);
        for trial in 0..TRIALS {
            let mut rng = Rng::new(trial);
            let f = shift_cents(key.equal_tempered_hz(440.0), rng.range(-60.0, 30.0));
            let env = Environment { seed: trial, ..Default::default() };
            let x = render(&[Note::single(key.get(), f, typical_b(key.get()))], 2.1, &env);
            let mut timed = |sounding| {
                let t = Instant::now();
                let r = analyzer.measure(&x[4800..], 48e3, &Request::new(key, 440.0, sounding));
                (r, t.elapsed().as_secs_f64() * 1e3 / TRIALS as f64)
            };
            let (r, ms) = timed(1);
            single_ms += ms;
            chorus_ms += timed(map.strings(key)).1;
            match r {
                Ok(m) => errors.push(cents_between(m.f1_hz, f).abs()),
                Err(_) => rejected += 1,
            }
        }
        errors.sort_by(f64::total_cmp);
        let p95 = errors.get((errors.len() * 95).div_ceil(100).saturating_sub(1));
        let p95 = p95.map_or("brak".into(), |v| format!("{v:.3}"));
        println!("{:>7} {p95:>9} {rejected:>11} {single_ms:>15.1} {chorus_ms:>11.1}", key.get());
    }
}
