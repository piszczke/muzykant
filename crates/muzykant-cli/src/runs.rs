//! Runs in the database: import of a recording, the report and measuring again.

use crate::set::{self, Set};
use anyhow::{Context, bail};
use muzykant_core::{
    DSP_VERSION, KeyIndex, Measurement, StringMap, cents_between,
    diagnosis::{Advice, Diagnosis, Dominant, Spread, Suspicion, Verdict, diagnose},
    sequence::{Plan, analyze},
};
use muzykant_store::{Db, NewPiano, Piano, Run, RunKind};
use std::path::{Path, PathBuf};

#[derive(clap::Args)]
pub struct ImportArgs {
    /// Nagranie WAV: 88 klawiszy po kolei od A0 albo zestaw krótki.
    pub input: PathBuf,
    /// Folder z bazą i nagraniami. Powstanie, jeśli go nie ma.
    #[arg(long)]
    pub db: PathBuf,
    /// Nazwa instrumentu. Nowa nazwa zakłada nowy profil.
    #[arg(long)]
    pub piano: String,
    #[arg(long, default_value = "full")]
    pub set: Set,
    /// Wysokość A4 w Hz dla nowego profilu.
    #[arg(long, default_value_t = 440.0)]
    pub a4: f64,
}

#[derive(clap::Args)]
pub struct RunArgs {
    /// Folder z bazą i nagraniami.
    #[arg(long)]
    pub db: PathBuf,
    /// Numer runu. Domyślnie ostatni.
    #[arg(long)]
    pub run: Option<i64>,
}

/// Kept before each strike, so that measuring again sees the onset.
const LEAD_IN_S: f64 = 0.15;
const LONGEST_CLIP_S: f64 = 5.0;

pub fn import(args: &ImportArgs) -> anyhow::Result<i64> {
    let sound = muzykant_store::wav::read(&args.input)
        .with_context(|| format!("nie mogę wczytać {}", args.input.display()))?;
    if !(380.0..=480.0).contains(&args.a4) {
        bail!("A4 musi być między 380 a 480 Hz");
    }
    let mut db = Db::open(&args.db)?;
    let piano = match db.pianos()?.into_iter().find(|p| p.profile.name == args.piano) {
        Some(p) => p,
        None => {
            let profile = NewPiano {
                name: args.piano.clone(),
                model: String::new(),
                notes: String::new(),
                a4_hz: args.a4,
                map: StringMap::default(),
            };
            Piano { id: db.add_piano(&profile)?, profile }
        }
    };
    let plan = set::plan(args.set, piano.profile.a4_hz, piano.profile.map.clone(), false);
    let fs = f64::from(sound.sample_rate);
    let found = analyze(&sound.samples, fs, &plan);
    if found.strikes.iter().all(|s| s.reading.is_none()) {
        bail!("w nagraniu nie ma żadnego pewnego odczytu; run nie powstał");
    }
    let run = db.start_run(piano.id, RunKind::Diagnosis, piano.profile.a4_hz, "WAV")?;
    let at = |s: f64| ((s * fs).max(0.0) as usize).min(sound.samples.len());
    for (i, strike) in found.strikes.iter().enumerate() {
        let Some(m) = &strike.reading else { continue };
        let next = found.strikes.get(i + 1).map_or(f64::INFINITY, |s| s.start_s);
        let to = next.min(strike.start_s + LONGEST_CLIP_S);
        let clip = &sound.samples[at(strike.start_s - LEAD_IN_S)..at(to)];
        db.add_strike(run, None, m, sound.sample_rate, clip)?;
    }
    db.finish_run(run)?;
    Ok(run)
}

fn find(db: &Db, wanted: Option<i64>) -> anyhow::Result<(Piano, Run)> {
    let pianos = db.pianos()?;
    let run = match wanted {
        Some(id) => db.run(id)?.with_context(|| format!("nie ma runu {id}"))?,
        None => {
            let mut all = Vec::new();
            for p in &pianos {
                all.extend(db.runs(p.id)?);
            }
            all.into_iter().max_by_key(|r| r.id).context("baza nie ma jeszcze żadnego runu")?
        }
    };
    let piano = pianos.into_iter().find(|p| p.id == run.piano_id).context("run bez instrumentu")?;
    Ok((piano, run))
}

fn open(folder: &Path) -> anyhow::Result<Db> {
    // Reading must not create an empty database after a typo.
    if !folder.join("muzykant.db").exists() {
        bail!("w {} nie ma bazy muzykanta", folder.display());
    }
    Ok(Db::open(folder)?)
}

pub fn diagnosis(db: &Db, piano: &Piano, run: &Run) -> anyhow::Result<Diagnosis> {
    let open_strings: Vec<Measurement> = db
        .strikes(run.id)?
        .into_iter()
        .filter(|s| s.string.is_none())
        .map(|s| s.measurement)
        .collect();
    diagnose(&open_strings, &piano.profile.map, run.a4_hz).context("run nie ma żadnych odczytów")
}

pub fn report(args: &RunArgs) -> anyhow::Result<()> {
    let db = open(&args.db)?;
    let (piano, run) = find(&db, args.run)?;
    let d = diagnosis(&db, &piano, &run)?;
    // A name from someone else's database must not steer the terminal.
    let name: String = piano.profile.name.chars().filter(|c| !c.is_control()).collect();
    println!("{name}, run {}, A4 = {} Hz", run.id, run.a4_hz);
    println!("Zmierzone klawisze: {} z 88", d.keys.len());
    println!(
        "W tolerancji: {:.0}%   poza: {:.0}%   niejasne: {:.0}%",
        d.share(Verdict::InTolerance),
        d.share(Verdict::OutOfTolerance),
        d.share(Verdict::Unclear)
    );
    println!("Mediana odchyłki od krzywej docelowej: {:+.1} c", d.median_offset_cents);
    println!(
        "Zalecenie: {}",
        match d.advice {
            Advice::FineTuning => "strojenie dokładne",
            Advice::PitchRaiseFirst => "najpierw przejście zgrubne",
            Advice::CallTechnician =>
                "instrument jest niżej o ok. pół tonu; najpierw obejrzy go stroiciel",
        }
    );
    println!("\nklawisz          Hz   od celu [c]   rozjazd [c]   rozstrojenie");
    for k in &d.keys {
        let spread = match k.spread {
            Spread::OneString => "1 struna".into(),
            Spread::Cents(c) => format!("{c:.1}"),
            Spread::Unresolved(limit) => format!("< {limit:.1}"),
        };
        let part = match (k.verdict(), k.dominant()) {
            (Verdict::InTolerance, _) => "",
            (Verdict::Unclear, _) => "unison do sprawdzenia",
            (_, Dominant::Offset) => "wysokość",
            (_, Dominant::Spread) => "rozjazd strun",
        };
        println!(
            "{:>7} {:>11.3} {:>+13.1} {:>13} {:>9.0}%  {part}",
            k.key.get(),
            k.f1_hz,
            k.offset_cents,
            spread,
            k.percent()
        );
    }
    if !d.suspects.is_empty() {
        println!("\nDo sprawdzenia (klawisz, nie konkretna struna):");
        for (key, why) in &d.suspects {
            let why = match why {
                Suspicion::WideSpread(c) => format!("struny rozjechane o {c:.1} c"),
                Suspicion::StandsOut(c) => format!("odstaje od sąsiadów o {c:+.1} c"),
                Suspicion::OddInharmonicity(r) => {
                    format!("nietypowa inharmoniczność ({r:.1} raza względem sąsiadów)")
                }
                Suspicion::NoReading => "brak odczytu".into(),
            };
            println!("{:>7}  {why}", key.get());
        }
    }
    Ok(())
}

pub struct Replayed {
    pub key: KeyIndex,
    pub old_hz: f64,
    /// `None` when the current algorithm rejects the recording.
    pub new_hz: Option<f64>,
}

pub fn remeasure(db: &Db, piano: &Piano, run: &Run) -> anyhow::Result<Vec<Replayed>> {
    let mut out = Vec::new();
    for s in db.strikes(run.id)? {
        let sound = muzykant_store::wav::read(&s.wav)
            .with_context(|| format!("nie mogę wczytać {}", s.wav.display()))?;
        let key = s.measurement.key;
        let plan = Plan {
            keys: vec![key],
            strikes_per_key: 1,
            a4_hz: run.a4_hz,
            map: piano.profile.map.clone(),
            single_strings: s.string.is_some() || s.measurement.chorus.sounding == 1,
        };
        let found = analyze(&sound.samples, f64::from(sound.sample_rate), &plan);
        let new_hz = found.strikes.into_iter().find_map(|s| s.reading).map(|m| m.f1_hz);
        out.push(Replayed { key, old_hz: s.measurement.f1_hz, new_hz });
    }
    Ok(out)
}

/// Shows what the current algorithm would read. The stored readings stay as they were.
pub fn replay(args: &RunArgs) -> anyhow::Result<()> {
    let db = open(&args.db)?;
    let (piano, run) = find(&db, args.run)?;
    let all = remeasure(&db, &piano, &run)?;
    println!("Run {} zmierzony ponownie, dsp_version {DSP_VERSION}. Baza bez zmian.", run.id);
    println!("\nklawisz     było [Hz]     jest [Hz]   różnica [c]");
    let mut moved = Vec::new();
    for r in &all {
        match r.new_hz {
            Some(hz) => {
                let c = cents_between(hz, r.old_hz);
                moved.push(c.abs());
                println!("{:>7} {:>13.3} {hz:>13.3} {c:>+13.2}", r.key.get(), r.old_hz);
            }
            None => println!("{:>7} {:>13.3}   brak odczytu", r.key.get(), r.old_hz),
        }
    }
    moved.sort_by(f64::total_cmp);
    if let Some(m) = moved.get(moved.len() / 2) {
        println!("\nMediana różnicy: {m:.2} c. Bez odczytu: {}.", all.len() - moved.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_synth::VirtualPiano;

    /// Phase 3 in miniature: the same piano recorded twice.
    #[test]
    fn two_recordings_of_one_piano_agree_with_each_other_and_with_the_truth() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("baza");
        let mut piano = VirtualPiano::out_of_tune(7, 440.0);
        let mut runs = Vec::new();
        for i in 0..2 {
            let mut x = Vec::new();
            for key in 1..=88 {
                x.extend(piano.strike(key, [true; 3], 2.4, 48_000));
            }
            let input = dir.path().join(format!("{i}.wav"));
            muzykant_store::wav::write(&input, 48_000, &x).unwrap();
            let args = ImportArgs {
                input,
                db: folder.clone(),
                piano: "Próbne".into(),
                set: Set::Full,
                a4: 440.0,
            };
            runs.push(import(&args).unwrap());
        }
        let db = open(&folder).unwrap();
        assert_eq!(db.pianos().unwrap().len(), 1);
        let d: Vec<Diagnosis> = runs
            .iter()
            .map(|r| {
                let (piano, run) = find(&db, Some(*r)).unwrap();
                diagnosis(&db, &piano, &run).unwrap()
            })
            .collect();
        let (mut apart, mut wrong) = (Vec::new(), Vec::new());
        for a in &d[0].keys {
            let mut truth = piano.strings_hz(a.key.get()).to_vec();
            truth.sort_by(f64::total_cmp);
            // A chorus has no single pitch. Beating can push the reading a little past the
            // outermost string (knowledge base, 4.3).
            let (lo, hi) = (truth[0], truth[truth.len() - 1]);
            if cents_between(a.f1_hz, lo) < -3.5 || cents_between(a.f1_hz, hi) > 3.5 {
                wrong.push((a.key, a.f1_hz, truth.clone()));
            }
            if let Some(b) = d[1].keys.iter().find(|b| b.key == a.key) {
                apart.push((a.offset_cents - b.offset_cents).abs());
            }
        }
        apart.sort_by(f64::total_cmp);
        println!("keys {} / {}, median apart {}", d[0].keys.len(), d[1].keys.len(), apart[44]);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(d.iter().all(|d| d.keys.len() >= 86));
        assert!(apart[apart.len() / 2] <= 1.0);

        let (piano, run) = find(&db, None).unwrap();
        assert_eq!(run.id, runs[1]);
        let again = remeasure(&db, &piano, &run).unwrap();
        let bad: Vec<_> = again
            .iter()
            .filter(|r| r.new_hz.is_none_or(|hz| cents_between(hz, r.old_hz).abs() > 0.5))
            .map(|r| (r.key, r.old_hz, r.new_hz))
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn a_typo_in_the_folder_does_not_create_a_database() {
        let dir = tempfile::tempdir().unwrap();
        assert!(report(&RunArgs { db: dir.path().join("x"), run: None }).is_err());
        assert!(!dir.path().join("x").exists());
    }
}
