//! `analyze --set`: a recording of the whole test protocol (knowledge base, 12.1).

use crate::analyze::Args;
use anyhow::{Context, bail};
use muzykant_core::{
    KeyIndex, StringMap, cents_between,
    sequence::{Plan, Sequence, analyze},
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Set {
    /// 10 klawiszy po 3 uderzenia: A0, C1, C2, A2, A3, A4, A5, A6, F♯7, C8.
    Short,
    /// 88 klawiszy po jednym uderzeniu, od A0 do C8.
    Full,
}

const SHORT: [u8; 10] = [1, 4, 16, 25, 37, 49, 61, 73, 82, 88];

pub fn plan(set: Set, a4_hz: f64, map: StringMap, single_strings: bool) -> Plan {
    let (keys, strikes_per_key) = match set {
        Set::Short => (SHORT.iter().filter_map(|k| KeyIndex::new(*k)).collect(), 3),
        Set::Full => (KeyIndex::all().collect(), 1),
    };
    Plan { keys, strikes_per_key, a4_hz, map, single_strings }
}

#[derive(Debug, Serialize)]
pub struct KeyRow {
    pub key: u8,
    pub strikes: usize,
    pub f1_hz: f64,
    /// Against equal temperament, which is what a synthesizer plays.
    pub et_cents: f64,
    /// Highest minus lowest strike.
    pub repeat_cents: Option<f64>,
    pub spread_cents: Option<f64>,
    pub b: Option<f64>,
    pub partials: usize,
    pub snr_db: f64,
    /// The other stereo channel minus this one.
    pub other_channel_cents: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub noise_dbfs: Option<f64>,
    pub strikes: usize,
    /// Start times of strikes that gave no reading, in seconds.
    pub unread_at_s: Vec<f64>,
    pub missing_keys: Vec<u8>,
    /// Common offset: the difference of clocks, or a piano tuned lower as a whole.
    pub median_cents: Option<f64>,
    /// 95% of keys lie within this of the median.
    pub p95_from_median_cents: Option<f64>,
    pub keys: Vec<KeyRow>,
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    (n > 0).then(|| (v[(n - 1) / 2] + v[n / 2]) / 2.0)
}

fn pitch(s: &Sequence, key: KeyIndex) -> Option<f64> {
    median(readings(s, key).map(|m| m.f1_hz).collect())
}

fn readings(s: &Sequence, key: KeyIndex) -> impl Iterator<Item = &muzykant_core::Measurement> {
    s.strikes.iter().filter_map(|s| s.reading.as_ref()).filter(move |m| m.key == key)
}

fn report(main: &Sequence, other: Option<&Sequence>, plan: &Plan) -> Report {
    let mut missing_keys = Vec::new();
    let mut keys = Vec::new();
    for key in &plan.keys {
        let Some(f1_hz) = pitch(main, *key) else {
            missing_keys.push(key.get());
            continue;
        };
        let all: Vec<_> = readings(main, *key).collect();
        let (lo, hi) =
            all.iter().fold((f64::MAX, f64::MIN), |(l, h), m| (l.min(m.f1_hz), h.max(m.f1_hz)));
        let typical = |f: &dyn Fn(&muzykant_core::Measurement) -> Option<f64>| {
            median(all.iter().filter_map(|m| f(m)).collect())
        };
        keys.push(KeyRow {
            key: key.get(),
            strikes: all.len(),
            f1_hz,
            et_cents: cents_between(f1_hz, key.equal_tempered_hz(plan.a4_hz)),
            repeat_cents: (all.len() > 1).then(|| cents_between(hi, lo)),
            spread_cents: typical(&|m| m.chorus.spread_cents()),
            b: typical(&|m| m.b),
            partials: all.iter().map(|m| m.partials.len()).max().unwrap_or(0),
            snr_db: typical(&|m| median(m.partials.iter().map(|p| p.snr_db).collect()))
                .unwrap_or(0.0),
            other_channel_cents: other
                .and_then(|o| pitch(o, *key))
                .map(|f| cents_between(f, f1_hz)),
        });
    }
    let median_cents = median(keys.iter().map(|k| k.et_cents).collect());
    let p95_from_median_cents = median_cents.map(|m| {
        let mut d: Vec<f64> = keys.iter().map(|k| (k.et_cents - m).abs()).collect();
        d.sort_by(f64::total_cmp);
        d[(d.len() * 95).div_ceil(100) - 1]
    });
    Report {
        noise_dbfs: main.noise_db,
        strikes: main.strikes.len(),
        unread_at_s: main
            .strikes
            .iter()
            .filter(|s| s.reading.is_none())
            .map(|s| s.start_s)
            .collect(),
        missing_keys,
        median_cents,
        p95_from_median_cents,
        keys,
    }
}

pub fn measure(set: Set, args: &Args) -> anyhow::Result<Report> {
    if args.input == "synth" {
        bail!("zestaw czytam tylko z pliku WAV");
    }
    if args.strings.is_some_and(|s| s != 1) {
        bail!("z zestawem działa tylko --strings 1 (reszta strun wyciszona albo syntezator)");
    }
    let r = muzykant_store::wav::read(args.input.as_ref())
        .with_context(|| format!("nie mogę wczytać {}", args.input))?;
    let plan = plan(set, args.a4, StringMap::default(), args.strings == Some(1));
    let fs = f64::from(r.sample_rate);
    // Two channels are independent work.
    let (main, other) = std::thread::scope(|s| {
        let other = r.other.as_deref().map(|x| s.spawn(|| analyze(x, fs, &plan)));
        (analyze(&r.samples, fs, &plan), other.and_then(|t| t.join().ok()))
    });
    Ok(report(&main, other.as_ref(), &plan))
}

pub fn run(set: Set, args: &Args) -> anyhow::Result<()> {
    let r = measure(set, args)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&r)?);
    } else {
        print(&r);
    }
    if r.keys.is_empty() {
        bail!("żaden klawisz nie dał pewnego odczytu");
    }
    Ok(())
}

fn print(r: &Report) {
    let or_dash = |v: Option<f64>, digits: usize| match v {
        Some(v) => format!("{v:.digits$}"),
        None => "–".into(),
    };
    match r.noise_dbfs {
        Some(n) => println!("Szum: {n:.1} dBFS"),
        None => println!("Szum: brak pomiaru, nagraj 5 s ciszy na początku"),
    }
    println!("Uderzenia: {}, bez odczytu: {}", r.strikes, r.unread_at_s.len());
    println!(
        "\nklawisz  uderzeń          Hz   od RT [c]  rozrzut [c]  rozjazd [c]  partiale  SNR [dB]  drugi kanał [c]"
    );
    for k in &r.keys {
        println!(
            "{:>7} {:>8} {:>11.3} {:>+11.2} {:>12} {:>12} {:>9} {:>9.0} {:>16}",
            k.key,
            k.strikes,
            k.f1_hz,
            k.et_cents,
            or_dash(k.repeat_cents, 2),
            or_dash(k.spread_cents, 1),
            k.partials,
            k.snr_db,
            or_dash(k.other_channel_cents, 2),
        );
    }
    println!("\nRT to równa temperacja: punkt odniesienia dla syntezatora, nie cel strojenia.");
    if let (Some(m), Some(p)) = (r.median_cents, r.p95_from_median_cents) {
        println!("Wspólne przesunięcie (mediana): {m:+.2} c. 95% klawiszy w ±{p:.2} c od niego.");
    }
    if !r.missing_keys.is_empty() {
        let list: Vec<_> = r.missing_keys.iter().map(u8::to_string).collect();
        println!("Klawisze bez odczytu: {}", list.join(", "));
    }
    if !r.unread_at_s.is_empty() {
        let list: Vec<_> = r.unread_at_s.iter().map(|t| format!("{t:.1} s")).collect();
        println!("Uderzenia bez odczytu: {}", list.join(", "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_synth::{Environment, Note, equal_tempered_hz, render};

    /// Phase 1A in miniature: a synthesizer whose clock is 50 ppm fast, in 44.1 kHz.
    #[test]
    fn clock_offset_shows_up_as_the_median() {
        let mut x = render(&[], 1.5, &env(77));
        for (i, key) in SHORT.iter().flat_map(|k| [*k; 3]).enumerate() {
            // The last A4 is not played.
            if i == 17 {
                continue;
            }
            let f = equal_tempered_hz(key, 440.0) * 1.000_05;
            x.extend(render(&[Note::single(key, f, 0.0)], 1.5, &env(i as u64)));
            x.extend(render(&[], 0.4, &env(100 + i as u64)));
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("krotki.wav");
        muzykant_store::wav::write(&path, 44_100, &x).unwrap();
        let args = Args {
            input: path.to_str().unwrap().into(),
            key: None,
            set: Some(Set::Short),
            strings: Some(1),
            a4: 440.0,
            json: false,
        };
        let r = measure(Set::Short, &args).unwrap();
        assert!(r.missing_keys.is_empty() && r.unread_at_s.is_empty(), "{r:?}");
        assert_eq!(r.keys.iter().map(|k| k.strikes).sum::<usize>(), 29);
        assert!((r.median_cents.unwrap() - 0.087).abs() < 0.05, "{r:?}");
        assert!(r.p95_from_median_cents.unwrap() < 0.3, "{r:?}");
        assert!(r.noise_dbfs.is_some());
    }

    fn env(seed: u64) -> Environment {
        Environment { sample_rate: 44_100, snr_db: Some(45.0), mic_low_cut_hz: 60.0, seed }
    }
}
