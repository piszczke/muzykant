//! The only thread that touches the database, so that a slow disk never stops the picture.

use muzykant_core::{
    KeyIndex, Measurement, StringIndex, TargetCurve, diagnosis::Diagnosis, diagnosis::diagnose,
};
use muzykant_store::{Action, Db, NewPiano, Piano, Report, RunKind, Settings, StoreError};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
};

#[derive(Debug)]
pub enum Command {
    /// Adds the piano, or updates the one with this id, and starts or resumes its run.
    Begin {
        id: Option<i64>,
        profile: NewPiano,
        device: String,
    },
    Strike {
        run: i64,
        /// `None` when the whole chorus sounded.
        string: Option<StringIndex>,
        measurement: Box<Measurement>,
        sample_rate: u32,
        audio: Vec<f32>,
    },
    Skip {
        run: i64,
        key: KeyIndex,
    },
    TakeBack {
        run: i64,
        key: KeyIndex,
    },
    Finish {
        piano: Piano,
        run: i64,
    },
    /// Looks up the last finished diagnosis.
    Prepare {
        piano: i64,
    },
    /// Starts or resumes tuning to this curve.
    Tune {
        piano: Box<Piano>,
        curve: Box<TargetCurve>,
        device: String,
    },
    Action {
        run: i64,
        action: Action,
    },
    SaveSettings(Settings),
    /// Keeps a reading that looks wrong.
    Report {
        report: Box<Report>,
        audio: Vec<f32>,
    },
    EndTuning {
        run: i64,
    },
}

#[derive(Debug)]
pub enum Reply {
    Settings(Settings),
    Pianos(Vec<Piano>),
    Begun {
        piano: Box<Piano>,
        run: i64,
        readings: Vec<Measurement>,
        skipped: Vec<KeyIndex>,
    },
    NotSaved {
        key: KeyIndex,
        string: Option<StringIndex>,
        reason: String,
    },
    Finished(Box<Diagnosis>),
    Prepared {
        piano: Box<Piano>,
        diagnosis: Box<Diagnosis>,
    },
    /// There is no finished diagnosis to tune from.
    NotDiagnosed,
    Tuning {
        piano: Box<Piano>,
        run: i64,
        curve: Box<TargetCurve>,
        done: Vec<(KeyIndex, StringIndex, f64)>,
    },
    /// The curve makes no sense, so nothing may be tuned to it.
    BadCurve,
    /// The run has no readings.
    NothingToShow,
    /// Where the recording is.
    Reported(PathBuf),
    Failed(String),
}

pub struct Keeper {
    commands: Option<Sender<Command>>,
    pub replies: Receiver<Reply>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Keeper {
    pub fn start(folder: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        let (commands, rx) = channel();
        let (tx, replies) = channel();
        let thread = std::thread::spawn(move || {
            let say = |r: Reply| {
                // Nobody listens only while the window is closing.
                let _ = tx.send(r);
                wake();
            };
            match Db::open(&folder) {
                Ok(db) => {
                    say(Reply::Settings(Settings::load(&folder)));
                    work(db, &folder, &rx, &say);
                }
                Err(e) => say(Reply::Failed(e.to_string())),
            }
        });
        Self { commands: Some(commands), replies, thread: Some(thread) }
    }

    /// Returns false when the database is not available.
    pub fn send(&self, command: Command) -> bool {
        self.commands.as_ref().is_some_and(|c| c.send(command).is_ok())
    }
}

impl Drop for Keeper {
    /// Closing the window right after a strike must not lose it.
    fn drop(&mut self) {
        self.commands = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn work(mut db: Db, folder: &Path, commands: &Receiver<Command>, say: &impl Fn(Reply)) {
    let pianos = |db: &Db| match db.pianos() {
        Ok(p) => say(Reply::Pianos(p)),
        Err(e) => say(Reply::Failed(e.to_string())),
    };
    pianos(&db);
    for command in commands {
        let begins = matches!(command, Command::Begin { .. });
        match obey(&mut db, folder, command) {
            Ok(Some(reply)) => say(reply),
            Ok(None) => {}
            Err(e) => say(Reply::Failed(e.to_string())),
        }
        if begins {
            pianos(&db);
        }
    }
}

fn obey(db: &mut Db, folder: &Path, command: Command) -> Result<Option<Reply>, StoreError> {
    Ok(match command {
        Command::Begin { id, profile, device } => {
            let piano = match id {
                Some(id) => {
                    let piano = Piano { id, profile };
                    db.update_piano(&piano)?;
                    piano
                }
                None => Piano { id: db.add_piano(&profile)?, profile },
            };
            let run = match db.unfinished_run(piano.id, RunKind::Diagnosis)? {
                // Readings at another pitch would not mix.
                Some(r) if r.a4_hz == piano.profile.a4_hz => r.id,
                _ => db.start_run(piano.id, RunKind::Diagnosis, piano.profile.a4_hz, &device)?,
            };
            let readings = db.strikes(run)?.into_iter().map(|s| s.measurement).collect();
            let (piano, skipped) = (Box::new(piano), db.skipped_keys(run)?);
            Some(Reply::Begun { piano, run, readings, skipped })
        }
        Command::Strike { run, string, measurement, sample_rate, audio } => {
            let key = measurement.key;
            // Measuring a key again replaces the old reading, but only once the new one is safe.
            let old: Vec<i64> = strikes_of(db, run, key, string)?;
            match db.add_strike(run, string, &measurement, sample_rate, &audio) {
                Ok(_) => {
                    for id in old {
                        db.discard_strike(id)?;
                    }
                    None
                }
                Err(e) => Some(Reply::NotSaved { key, string, reason: e.to_string() }),
            }
        }
        Command::Skip { run, key } => {
            db.skip_key(run, key)?;
            None
        }
        Command::TakeBack { run, key } => {
            for id in strikes_of(db, run, key, None)? {
                db.discard_strike(id)?;
            }
            db.unskip_key(run, key)?;
            None
        }
        Command::Finish { piano, run } => {
            let all: Vec<_> = db.strikes(run)?.into_iter().map(|s| s.measurement).collect();
            match diagnose(&all, &piano.profile.map, piano.profile.a4_hz) {
                Some(d) => {
                    db.save_curve(run, &d.curve)?;
                    db.finish_run(run)?;
                    Some(Reply::Finished(Box::new(d)))
                }
                None => Some(Reply::NothingToShow),
            }
        }
        Command::Prepare { piano } => {
            let piano = db.pianos()?.into_iter().find(|p| p.id == piano);
            let Some(piano) = piano else { return Ok(Some(Reply::NotDiagnosed)) };
            Some(match last_diagnosis(db, &piano)? {
                Some((_, d)) => Reply::Prepared { piano: Box::new(piano), diagnosis: Box::new(d) },
                None => Reply::NotDiagnosed,
            })
        }
        Command::Tune { piano, curve, device } => {
            if !curve.is_plausible() {
                return Ok(Some(Reply::BadCurve));
            }
            let diagnosis = last_diagnosis(db, &piano)?.map_or(0, |(run, _)| run);
            let old = db.unfinished_run(piano.id, RunKind::Fine)?;
            let old_curve = match old.as_ref().map(|r| db.curve(r.id)).transpose() {
                Ok(c) => c.flatten(),
                // Damaged, so the work starts anew from the diagnosis.
                Err(StoreError::Json(_)) => None,
                Err(e) => return Err(e),
            };
            let (run, curve) = match (old, old_curve) {
                // A newer diagnosis has made the old curve out of date.
                (Some(r), Some(c)) if r.id > diagnosis => (r.id, Box::new(c)),
                (old, _) => {
                    if let Some(r) = old {
                        db.finish_run(r.id)?;
                    }
                    let a4_hz = piano.profile.a4_hz;
                    let run = db.start_run(piano.id, RunKind::Fine, a4_hz, &device)?;
                    db.save_curve(run, &curve)?;
                    (run, curve)
                }
            };
            let strikes = db.strikes(run)?.into_iter();
            let done = strikes
                .filter_map(|s| Some((s.measurement.key, s.string?, s.measurement.f1_hz)))
                .collect();
            Some(Reply::Tuning { piano, run, curve, done })
        }
        Command::Action { run, action } => {
            db.add_action(run, &action)?;
            None
        }
        Command::SaveSettings(settings) => {
            settings.save(folder)?;
            None
        }
        Command::Report { report, audio } => Some(Reply::Reported(report.save(folder, &audio)?)),
        Command::EndTuning { run } => {
            db.finish_run(run)?;
            None
        }
    })
}

/// Last finished diagnosis at the pitch of the profile.
fn last_diagnosis(db: &Db, piano: &Piano) -> Result<Option<(i64, Diagnosis)>, StoreError> {
    let runs = db.runs(piano.id)?.into_iter().rev();
    let run = runs
        .filter(|r| r.kind == RunKind::Diagnosis && r.a4_hz == piano.profile.a4_hz)
        .find(|r| r.finished_at.is_some());
    let Some(run) = run else { return Ok(None) };
    let all: Vec<_> = db.strikes(run.id)?.into_iter().map(|s| s.measurement).collect();
    Ok(diagnose(&all, &piano.profile.map, run.a4_hz).map(|d| (run.id, d)))
}

fn strikes_of(
    db: &Db,
    run: i64,
    key: KeyIndex,
    string: Option<StringIndex>,
) -> Result<Vec<i64>, StoreError> {
    let all = db.strikes(run)?;
    Ok(all
        .into_iter()
        .filter(|s| s.measurement.key == key && s.string == string)
        .map(|s| s.id)
        .collect())
}

/// Where data lives unless `--db` says otherwise.
pub fn default_folder() -> PathBuf {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    var("LOCALAPPDATA")
        .or_else(|| var("XDG_DATA_HOME"))
        .or_else(|| var("HOME").map(|h| h.join(".local/share")))
        .unwrap_or_else(|| Path::new(".").to_owned())
        .join("muzykant")
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_core::{Chorus, DSP_VERSION, StringMap, TargetCurve};
    use std::time::Duration;

    fn begin(k: &Keeper, id: Option<i64>, a4_hz: f64) -> (Box<Piano>, i64, usize, usize) {
        let profile = NewPiano {
            name: "Salon".into(),
            model: String::new(),
            notes: String::new(),
            a4_hz,
            map: StringMap::default(),
        };
        assert!(k.send(Command::Begin { id, profile, device: "test".into() }));
        loop {
            match k.replies.recv_timeout(Duration::from_secs(10)).unwrap() {
                Reply::Begun { piano, run, readings, skipped } => {
                    return (piano, run, readings.len(), skipped.len());
                }
                Reply::Pianos(_) | Reply::Settings(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    fn strike(run: i64, key: KeyIndex) -> Command {
        let measurement = Box::new(Measurement {
            key,
            f1_hz: TargetCurve::typical(440.0).f1_hz(key),
            b: None,
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: Vec::new(),
            chorus: Chorus { sounding: 1, pitches_hz: Vec::new(), resolution_cents: 0.0 },
            dsp_version: DSP_VERSION,
        });
        Command::Strike {
            run,
            string: None,
            measurement,
            sample_rate: 48_000,
            audio: vec![0.1; 100],
        }
    }

    #[test]
    fn closing_the_window_loses_nothing_and_the_run_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        let k = Keeper::start(dir.path().into(), || {});
        let (piano, run, ..) = begin(&k, None, 440.0);
        for key in [1, 2, 2, 3] {
            k.send(strike(run, KeyIndex::new(key).unwrap()));
        }
        k.send(Command::Skip { run, key: KeyIndex::new(4).unwrap() });
        k.send(Command::TakeBack { run, key: KeyIndex::new(3).unwrap() });
        drop(k);

        let k = Keeper::start(dir.path().into(), || {});
        // Key 2 was measured twice and counts once; key 3 was taken back.
        assert_eq!(begin(&k, Some(piano.id), 440.0), (piano.clone(), run, 2, 1));
        k.send(Command::Finish { piano: *piano.clone(), run });
        let finished = std::iter::from_fn(|| k.replies.recv_timeout(Duration::from_secs(10)).ok())
            .find_map(|r| if let Reply::Finished(d) = r { Some(d) } else { None });
        assert_eq!(finished.unwrap().keys.len(), 2);
        assert_ne!(begin(&k, Some(piano.id), 440.0).1, run, "a finished run is not reopened");
    }

    #[test]
    fn readings_at_another_pitch_go_to_another_run() {
        let dir = tempfile::tempdir().unwrap();
        let k = Keeper::start(dir.path().into(), || {});
        let (piano, run, ..) = begin(&k, None, 440.0);
        k.send(strike(run, KeyIndex::A4));
        let (_, other, readings, _) = begin(&k, Some(piano.id), 442.0);
        assert!(other != run && readings == 0);
    }

    #[test]
    fn an_unusable_folder_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        std::fs::write(&file, "x").unwrap();
        let k = Keeper::start(file, || {});
        let reply = k.replies.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(matches!(reply, Reply::Failed(_)));
    }
}
