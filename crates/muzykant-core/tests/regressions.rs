//! Failures seen on a real piano (knowledge base, 4.3), rebuilt from synthesis.
#![allow(clippy::unwrap_used)]

use muzykant_core::{
    Analyzer, KeyIndex, Measurement, Meter, MeterEvent, Rejection, Request, cents_between,
    shift_cents,
};
use muzykant_synth::{Environment, Note, Rng, VirtualPiano, equal_tempered_hz, render, typical_b};

const FS: f64 = 48e3;

fn note(key: u8, cents: f64) -> Note {
    Note::single(key, shift_cents(equal_tempered_hz(key, 440.0), cents), typical_b(key))
}

fn measure(target: u8, sounding: u8, notes: &[Note], seed: u64) -> Result<Measurement, Rejection> {
    let env = Environment { seed, ..Default::default() };
    let last = notes.iter().map(|n| n.start_s).fold(0.0, f64::max);
    let x = render(notes, last + 2.1, &env);
    let from = ((last + 0.1) * FS) as usize;
    Analyzer::default().measure(
        &x[from..],
        FS,
        &Request::new(KeyIndex::new(target).unwrap(), 440.0, sounding),
    )
}

fn offset(m: &Measurement) -> f64 {
    cents_between(m.f1_hz, m.key.equal_tempered_hz(440.0))
}

/// Runs `check` for every target key and lists the ones that failed.
fn every_key(from: u8, to: u8, check: impl Fn(u8) -> Option<String> + Sync) {
    let keys: Vec<u8> = (from..=to).collect();
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let bad: Vec<String> = std::thread::scope(|s| {
        let (keys, check) = (&keys, &check);
        let work = move |i: usize| {
            let mine = keys.iter().skip(i).step_by(threads);
            mine.filter_map(|k| check(*k).map(|e| format!("{k}: {e}"))).collect::<Vec<_>>()
        };
        let running: Vec<_> = (0..threads).map(|i| s.spawn(move || work(i))).collect();
        running.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{} keys failed:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn key_an_octave_below_is_not_a_reading() {
    every_key(13, 88, |k| measure(k, 1, &[note(k - 12, -8.0)], 7).ok().map(|m| format!("{m:?}")));
}

#[test]
fn key_an_octave_above_is_not_a_reading() {
    every_key(1, 76, |k| measure(k, 1, &[note(k + 12, 6.0)], 8).ok().map(|m| format!("{m:?}")));
}

#[test]
fn a_different_key_is_not_a_reading() {
    every_key(1, 88, |k| {
        let k = i32::from(k);
        [-19, -7, -5, -4, -3, 3, 4, 5, 7, 19].iter().find_map(|d| {
            let other = u8::try_from(k + d).ok().filter(|o| (1..=88).contains(o))?;
            let m = measure(k as u8, 1, &[note(other, 0.0)], 9).ok()?;
            Some(format!("key {d:+} read as {:.1} c, confidence {:.2}", offset(&m), m.confidence))
        })
    });
}

#[test]
fn piano_a_semitone_flat_is_still_found() {
    every_key(1, 88, |k| match measure(k, 1, &[note(k, -104.0)], 10) {
        Ok(m) if (offset(&m) + 104.0).abs() < 0.5 => None,
        other => Some(format!("{other:?}")),
    });
}

#[test]
fn previous_key_still_ringing_does_not_bend_the_reading() {
    every_key(1, 88, |k| {
        let mut rng = Rng::new(u64::from(k));
        let other = loop {
            let o = i32::from(k) + rng.range(-14.0, 14.0) as i32;
            if (1..=88).contains(&o) && o != i32::from(k) {
                break o as u8;
            }
        };
        // 14 dB quieter when the next key is struck.
        let old = Note { gain: 0.2, ..note(other, 5.0) };
        match measure(k, 1, &[old, note(k, -9.0)], 11) {
            Ok(m) if (offset(&m) + 9.0).abs() < 0.5 => None,
            other_reading => Some(format!("after {other}: {other_reading:?}")),
        }
    });
}

#[test]
fn chorus_twenty_cents_apart_shows_every_string() {
    every_key(15, 88, |k| {
        let f = equal_tempered_hz(k, 440.0);
        let truth: Vec<f64> = if k < 37 { vec![-14.0, 6.0] } else { vec![-14.0, -3.0, 6.0] };
        let strings_hz = truth.iter().map(|c| shift_cents(f, *c)).collect();
        match measure(k, truth.len() as u8, &[Note { strings_hz, ..note(k, 0.0) }], 12) {
            Ok(m) if m.chorus.is_resolved() => {
                let got: Vec<f64> =
                    m.chorus.pitches_hz.iter().map(|p| cents_between(*p, f)).collect();
                let ok = got.iter().zip(&truth).all(|(a, b)| (a - b).abs() < 1.0);
                (!ok).then(|| format!("{got:.2?}"))
            }
            Ok(m) => Some(format!("unresolved, resolution {:.1}", m.chorus.resolution_cents)),
            Err(e) => Some(e.to_string()),
        }
    });
}

#[test]
fn merged_strings_are_reported_as_unresolved() {
    every_key(37, 60, |k| {
        let f = equal_tempered_hz(k, 440.0);
        let strings_hz = [-0.3, 0.0, 0.3].iter().map(|c| shift_cents(f, *c)).collect();
        match measure(k, 3, &[Note { strings_hz, ..note(k, 0.0) }], 13) {
            Ok(m) if !m.chorus.is_resolved() && offset(&m).abs() < 1.0 => None,
            other => Some(format!("{other:?}")),
        }
    });
}

#[test]
fn noise_never_becomes_a_reading() {
    let mut analyzer = Analyzer::default();
    for seed in 0..5 {
        let env = Environment { seed, ..Default::default() };
        let x = render(&[], 1.0, &env);
        for key in KeyIndex::all() {
            let r = analyzer.measure(&x, FS, &Request::new(key, 440.0, 1));
            assert!(r.is_err(), "key {key:?} seed {seed}: {r:?}");
        }
    }
}

fn stream(x: &[f32], request: Request, mut block: impl FnMut() -> usize) -> Vec<MeterEvent> {
    let mut meter = Meter::new(FS, request);
    let mut events = Vec::new();
    let mut rest = x;
    while !rest.is_empty() {
        let (now, later) = rest.split_at(block().clamp(1, rest.len()));
        meter.push(now, &mut events);
        rest = later;
    }
    meter.flush(&mut events);
    events
}

#[test]
fn stream_gives_one_settled_reading_per_strike_for_any_block_size() {
    let a4 = |start_s| Note { start_s, ..note(49, -6.4) };
    let env = Environment { snr_db: Some(35.0), ..Default::default() };
    let x = render(&[a4(0.5), a4(2.0), a4(3.5)], 5.0, &env);
    let req = Request::new(KeyIndex::A4, 440.0, 1);
    let mut rng = Rng::new(3);
    let whole = stream(&x, req, || usize::MAX);
    let settled: Vec<_> = whole
        .iter()
        .filter_map(|e| match e {
            MeterEvent::Settled(r) => Some(r.as_ref().unwrap()),
            _ => None,
        })
        .collect();
    assert_eq!(settled.len(), 3);
    assert!(settled.iter().all(|m| (offset(m) + 6.4).abs() < 0.3));
    for _ in 0..4 {
        let cut = stream(&x, req, || rng.range(1.0, 3000.0) as usize);
        assert_eq!(format!("{whole:?}"), format!("{cut:?}"));
    }
}

#[test]
fn needle_follows_a_string_being_tuned() {
    // Pitch glides from -20 to 0 cents while the string rings.
    let mut phase = 0.0f64;
    let x: Vec<f32> = (0..(3.0 * FS) as usize)
        .map(|i| {
            let t = i as f64 / FS;
            if t < 0.2 {
                return 0.0;
            }
            let c = -20.0 + 20.0 * ((t - 0.5) / 1.5).clamp(0.0, 1.0);
            phase += std::f64::consts::TAU * shift_cents(440.0, c) / FS;
            let partials = (1..=6).map(|n| (phase * f64::from(n)).sin() / f64::from(n));
            (0.1 * partials.sum::<f64>()) as f32
        })
        .zip(render(&[], 3.0, &Environment { snr_db: Some(25.0), ..Default::default() }))
        .map(|(tone, noise)| tone + noise)
        .collect();
    let req = Request { known_b: Some(0.0), ..Request::new(KeyIndex::A4, 440.0, 1) };
    let live: Vec<f64> = stream(&x, req, || 480)
        .iter()
        .filter_map(|e| match e {
            MeterEvent::Live(Ok(m)) => Some(offset(m)),
            _ => None,
        })
        .collect();
    assert!(live[0] < -18.0, "{live:?}");
    assert!(live.last().unwrap().abs() < 0.5, "{live:?}");
    // Never jumps back by more than the needle damping hides.
    assert!(live.windows(2).all(|w| w[1] > w[0] - 1.5), "{live:?}");
}

#[test]
fn after_the_tone_is_gone_there_is_no_reading() {
    let env = Environment { snr_db: Some(30.0), ..Default::default() };
    // C7 dies in about a second; keep listening for five.
    let x = render(&[Note { start_s: 0.5, ..note(76, 3.0) }], 6.0, &env);
    let req = Request::new(KeyIndex::new(76).unwrap(), 440.0, 1);
    let events = stream(&x, req, || 512);
    let faded = events.iter().position(|e| matches!(e, MeterEvent::Faded)).unwrap();
    assert_eq!(faded, events.len() - 1);
    for e in &events {
        if let MeterEvent::Live(Ok(m)) | MeterEvent::Settled(Ok(m)) = e {
            assert!((offset(m) - 3.0).abs() < 1.5, "{m:?}");
        }
    }
}

/// Found while preparing the synthesizer test: with a line input the noise is so low that
/// the coarse search saturated, and the cleaner the recording, the fewer keys were read.
#[test]
fn very_clean_recordings_are_read_on_every_key() {
    for snr in [45.0, 60.0, 80.0] {
        for inharmonic in [false, true] {
            every_key(1, 88, |k| {
                let f1 = shift_cents(equal_tempered_hz(k, 440.0), 3.0);
                let b = if inharmonic { typical_b(k) } else { 0.0 };
                let env = Environment {
                    snr_db: Some(snr),
                    mic_low_cut_hz: 60.0,
                    seed: u64::from(k),
                    ..Default::default()
                };
                let x = render(&[Note::single(k, f1, b)], 1.3, &env);
                let request = Request::new(KeyIndex::new(k).unwrap(), 440.0, 1);
                match Analyzer::default().measure(&x[4800..], FS, &request) {
                    Ok(m) if cents_between(m.f1_hz, f1).abs() < 0.1 => None,
                    other => Some(format!("{snr} dB: {:?}", other.map(|m| m.f1_hz))),
                }
            });
        }
    }
}

/// Strings a few cents apart used to be either rejected (one in seven) or placed by
/// extrapolating from high partials, once 19 cents away from every string.
#[test]
fn slightly_spread_choruses_are_read_near_their_strings() {
    let rejected = std::sync::atomic::AtomicUsize::new(0);
    let worst = std::sync::Mutex::new(0.0f64);
    for seed in 100..108 {
        every_key(15, 88, |k| {
            let mut piano = VirtualPiano::out_of_tune(seed, 440.0);
            piano.snr_db = if seed % 2 == 0 { 35.0 } else { 20.0 };
            let x = piano.strike(k, [true; 3], 2.4, 48_000);
            let strings = piano.strings_hz(k);
            let lo = strings.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = strings.iter().copied().fold(0.0, f64::max);
            let request = Request::new(KeyIndex::new(k).unwrap(), 440.0, strings.len() as u8);
            match Analyzer::default().measure(&x[12_000..], FS, &request) {
                Ok(m) => {
                    let outside = cents_between(lo, m.f1_hz).max(cents_between(m.f1_hz, hi));
                    let mut worst = worst.lock().unwrap();
                    *worst = worst.max(outside);
                    (outside > 3.5).then(|| format!("seed {seed}: {outside:.1} c outside"))
                }
                Err(_) => {
                    rejected.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    None
                }
            }
        });
    }
    let rejected = rejected.into_inner();
    println!("rejected {rejected}/592, worst {:.2} c outside", worst.into_inner().unwrap());
    assert!(rejected <= 10, "{rejected} of 592 rejected");
}
