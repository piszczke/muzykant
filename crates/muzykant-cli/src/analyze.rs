use crate::set::{self, Set};
use anyhow::{Context, bail};
use muzykant_core::{
    KeyIndex, Measurement, Meter, MeterEvent, Rejection, Request, StringMap, cents_between,
};
use muzykant_synth::{Environment, Note, equal_tempered_hz, render, typical_b};
use serde::Serialize;

#[derive(clap::Args)]
pub struct Args {
    /// Plik WAV albo słowo `synth` (dźwięk próbny 6,4 centa poniżej równej temperacji).
    pub input: String,
    /// Numer klawisza 1–88 (A4 = 49).
    #[arg(long, required_unless_present = "set")]
    pub key: Option<u8>,
    /// Nagranie całego zestawu testowego zamiast jednego klawisza.
    #[arg(long, conflicts_with = "key")]
    pub set: Option<Set>,
    /// Ile strun brzmi. Domyślnie wszystkie struny klawisza.
    #[arg(long)]
    pub strings: Option<u8>,
    /// Wysokość A4 w Hz.
    #[arg(long, default_value_t = 440.0)]
    pub a4: f64,
    /// Wynik w JSON, jeden obiekt na uderzenie.
    #[arg(long)]
    pub json: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Line<'a> {
    Measurement(&'a Measurement),
    Rejected(Rejection),
}

fn samples(args: &Args, key: KeyIndex, sounding: u8) -> anyhow::Result<(u32, Vec<f32>)> {
    if args.input == "synth" {
        let f = equal_tempered_hz(key.get(), args.a4) * (-6.4f64 / 1200.0).exp2();
        let mut note = Note::single(key.get(), f, typical_b(key.get()));
        note.strings_hz = vec![f; usize::from(sounding)];
        note.start_s = 0.5;
        return Ok((48_000, render(&[note], 3.5, &Environment::default())));
    }
    let r = muzykant_store::wav::read(args.input.as_ref())
        .with_context(|| format!("nie mogę wczytać {}", args.input))?;
    Ok((r.sample_rate, r.samples))
}

pub fn measure(args: &Args) -> anyhow::Result<Vec<Result<Measurement, Rejection>>> {
    let key = args.key.and_then(KeyIndex::new).context("klawisz musi mieć numer od 1 do 88")?;
    let sounding = args.strings.unwrap_or_else(|| StringMap::default().strings(key));
    if !(1..=3).contains(&sounding) {
        bail!("liczba strun musi być od 1 do 3");
    }
    if !(380.0..=480.0).contains(&args.a4) {
        bail!("A4 musi być między 380 a 480 Hz");
    }
    let (rate, x) = samples(args, key, sounding)?;
    let mut meter = Meter::new(f64::from(rate), Request::new(key, args.a4, sounding));
    let mut events = Vec::new();
    meter.push(&x, &mut events);
    meter.flush(&mut events);
    let settled = events.into_iter().filter_map(|e| match e {
        MeterEvent::Settled(r) => Some(r),
        _ => None,
    });
    Ok(settled.collect())
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    if let Some(set) = args.set {
        return set::run(set, args);
    }
    let strikes = measure(args)?;
    if strikes.is_empty() {
        bail!("w nagraniu nie ma żadnego uderzenia");
    }
    for (i, strike) in strikes.iter().enumerate() {
        if args.json {
            let line = match strike {
                Ok(m) => Line::Measurement(m),
                Err(e) => Line::Rejected(*e),
            };
            println!("{}", serde_json::to_string(&line)?);
        } else {
            print!("Uderzenie {}: ", i + 1);
            match strike {
                Ok(m) => print_measurement(m, args.a4),
                Err(e) => println!("brak odczytu ({})", reason(*e)),
            }
        }
    }
    if strikes.iter().all(Result::is_err) {
        bail!("żadne uderzenie nie dało pewnego odczytu");
    }
    Ok(())
}

fn print_measurement(m: &Measurement, a4: f64) {
    let et = cents_between(m.f1_hz, m.key.equal_tempered_hz(a4));
    println!(
        "{:.3} Hz ±{:.2} centa, pewność {:.0}%",
        m.f1_hz,
        m.uncertainty_cents,
        m.confidence * 100.0
    );
    println!("  partiale ponad szumem: {}", m.partials.len());
    println!("  względem równej temperacji: {et:+.2} centa (to nie jest cel strojenia)");
    match m.b {
        Some(b) => println!("  inharmoniczność B = {b:.2e}"),
        None => println!("  inharmoniczność: za mało partiali"),
    }
    if m.chorus.sounding > 1 {
        match m.chorus.spread_cents() {
            Some(s) => println!(
                "  chór: widać {} z {} strun, rozjazd {s:.1} centa",
                m.chorus.pitches_hz.len(),
                m.chorus.sounding
            ),
            None => println!(
                "  chór: strun nie da się rozdzielić (granica {:.1} centa)",
                m.chorus.resolution_cents
            ),
        }
    }
}

fn reason(r: Rejection) -> &'static str {
    match r {
        Rejection::TooShort => "za krótki dźwięk",
        Rejection::Clipped => "przesterowanie, odsuń mikrofon",
        Rejection::NoTone => "nie słychać tego klawisza",
        Rejection::KeyBelow => "brzmi jak klawisz oktawę lub duodecymę niżej",
        Rejection::OctaveAbove => "brzmi jak klawisz oktawę wyżej",
        Rejection::OtherNote => "głośniejszy jest inny dźwięk",
        Rejection::Uncertain => "odczyt niepewny",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(input: &str, key: u8, strings: u8) -> Args {
        Args {
            input: input.into(),
            key: Some(key),
            set: None,
            strings: Some(strings),
            a4: 440.0,
            json: false,
        }
    }

    #[test]
    fn synth_input_reads_back_its_detuning() {
        let strikes = measure(&args("synth", 49, 1)).unwrap();
        let [Ok(m)] = strikes.as_slice() else { panic!("{strikes:?}") };
        assert!((cents_between(m.f1_hz, 440.0) + 6.4).abs() < 0.3);
    }

    #[test]
    fn wav_at_44_1_khz_reads_the_same_pitch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a4.wav");
        let env = Environment { sample_rate: 44_100, ..Default::default() };
        let x = render(&[Note::single(49, 441.0, 7e-4)], 2.0, &env);
        muzykant_store::wav::write(&path, 44_100, &x).unwrap();
        let strikes = measure(&args(path.to_str().unwrap(), 49, 1)).unwrap();
        let [Ok(m)] = strikes.as_slice() else { panic!("{strikes:?}") };
        assert!(cents_between(m.f1_hz, 441.0).abs() < 0.3);
    }

    #[test]
    fn wrong_arguments_are_explained() {
        assert!(measure(&args("synth", 0, 1)).is_err());
        assert!(measure(&args("synth", 49, 4)).is_err());
        assert!(measure(&args("nie-ma.wav", 49, 1)).is_err());
    }
}
