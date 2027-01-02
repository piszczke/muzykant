//! The only thread that touches the database, so that a slow disk never stops the picture.

use muzykant_core::{
    DSP_VERSION, KeyIndex, Measurement, StringIndex, TargetCurve,
    diagnosis::{Diagnosis, diagnose},
    drift::{Drift, Heard, drift},
};
use muzykant_store::{Action, Db, NewPiano, Piano, Report, Run, RunKind, Settings, StoreError};
use std::{
    collections::BTreeMap,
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

/// What happened to the piano between an earlier measurement and the diagnosis.
#[derive(Clone, Debug)]
pub struct Since {
    pub days: i64,
    /// Whole keys as they were: after the last tuning, or in an older diagnosis.
    pub before: Vec<Heard>,
    pub keys: Drift,
    /// Strings measured one by one in the last two tunings. Only here can a string be named.
    pub strings: Option<Drift>,
}

#[derive(Debug)]
pub enum Reply {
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
    Finished {
        diagnosis: Box<Diagnosis>,
        since: Option<Box<Since>>,
    },
    Prepared {
        piano: Box<Piano>,
        diagnosis: Box<Diagnosis>,
        since: Option<Box<Since>>,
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
                Ok(db) => work(db, &folder, &rx, &say),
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
                    let since = since(db, &piano, run, &d)?.map(Box::new);
                    Some(Reply::Finished { diagnosis: Box::new(d), since })
                }
                None => Some(Reply::NothingToShow),
            }
        }
        Command::Prepare { piano } => {
            let piano = db.pianos()?.into_iter().find(|p| p.id == piano);
            let Some(piano) = piano else { return Ok(Some(Reply::NotDiagnosed)) };
            Some(match last_diagnosis(db, &piano)? {
                Some((run, d)) => Reply::Prepared {
                    since: since(db, &piano, run, &d)?.map(Box::new),
                    piano: Box::new(piano),
                    diagnosis: Box::new(d),
                },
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

/// Compares the diagnosis with what was known about each key before it.
fn since(
    db: &Db,
    piano: &Piano,
    run: i64,
    diagnosis: &Diagnosis,
) -> Result<Option<Since>, StoreError> {
    let runs = db.runs(piano.id)?;
    let Some(this) = runs.iter().find(|r| r.id == run) else { return Ok(None) };
    let (mut before, mut last) = (BTreeMap::new(), None);
    for r in runs.iter().filter(|r| r.id < run) {
        if r.kind == RunKind::Diagnosis && r.finished_at.is_none() {
            continue;
        }
        for s in db.strikes(r.id)? {
            let m = s.measurement;
            // Another version of the algorithm may read the same sound differently.
            if m.dsp_version != DSP_VERSION {
                continue;
            }
            last = Some(r.started_at);
            if s.string.is_none() || piano.profile.map.strings(m.key) == 1 {
                before.insert(m.key, m.f1_hz);
            } else {
                // One of its strings has been moved, so the old pitch of the key is history.
                before.remove(&m.key);
            }
        }
    }
    let heard = |(key, f1_hz)| Heard { key, string: None, f1_hz };
    let before: Vec<Heard> = before.into_iter().map(heard).collect();
    let now: Vec<Heard> = diagnosis.keys.iter().map(|k| heard((k.key, k.f1_hz))).collect();
    Ok(match (drift(&before, &now), last) {
        (Some(keys), Some(last)) => {
            let days = (this.started_at - last).max(0) / 86_400;
            Some(Since { days, before, keys, strings: strings_since(db, &runs, run)? })
        }
        _ => None,
    })
}

/// How the strings had moved between the end of one tuning and the beginning of the next.
fn strings_since(db: &Db, runs: &[Run], until: i64) -> Result<Option<Drift>, StoreError> {
    let (mut left, mut found) = (BTreeMap::new(), None);
    for r in runs.iter().filter(|r| r.id < until && r.kind == RunKind::Fine) {
        let actions = db.actions(r.id)?;
        let mut first = BTreeMap::new();
        for a in &actions {
            if let Some(hz) = a.from_hz {
                first.entry((a.key, a.string)).or_insert(hz);
            }
        }
        let list = |all: &BTreeMap<(KeyIndex, StringIndex), f64>| -> Vec<Heard> {
            let heard = |((key, string), hz): (&(KeyIndex, StringIndex), &f64)| Heard {
                key: *key,
                string: Some(*string),
                f1_hz: *hz,
            };
            all.iter().map(heard).collect()
        };
        if !actions.is_empty() {
            found = drift(&list(&left), &list(&first));
        }
        for a in &actions {
            match (a.stopped, a.to_hz) {
                (None, Some(hz)) => left.insert((a.key, a.string), hz),
                // Nobody knows where the string was left.
                _ => left.remove(&(a.key, a.string)),
            };
        }
    }
    Ok(found)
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
    use muzykant_core::{Chorus, StringMap, TargetCurve, shift_cents, tuning::StopReason};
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
                Reply::Pianos(_) => {}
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
            .find_map(|r| {
                if let Reply::Finished { diagnosis, .. } = r { Some(diagnosis) } else { None }
            });
        assert_eq!(finished.unwrap().keys.len(), 2);
        assert_ne!(begin(&k, Some(piano.id), 440.0).1, run, "a finished run is not reopened");
    }

    /// Keys 40 to 50, each string `cents` from the curve.
    fn tune(db: &mut Db, piano: i64, from: impl Fn(u8, u8) -> f64) -> i64 {
        let run = db.start_run(piano, RunKind::Fine, 440.0, "test").unwrap();
        let curve = TargetCurve::typical(440.0);
        for key in (40..=50).filter_map(KeyIndex::new) {
            let target_hz = curve.f1_hz(key);
            for string in (1..=3).filter_map(StringIndex::new) {
                let from_hz = Some(shift_cents(target_hz, from(key.get(), string.get())));
                let action = Action {
                    key,
                    string,
                    target_hz,
                    from_hz,
                    to_hz: Some(target_hz),
                    stopped: None,
                };
                db.add_action(run, &action).unwrap();
                db.add_strike(run, Some(string), &reading(key, 0.0), 48_000, &[0.1]).unwrap();
            }
        }
        run
    }

    fn reading(key: KeyIndex, cents: f64) -> Measurement {
        let f1_hz = shift_cents(TargetCurve::typical(440.0).f1_hz(key), cents);
        let chorus = Chorus { sounding: 3, pitches_hz: Vec::new(), resolution_cents: 0.0 };
        let (b, partials) = (None, Vec::new());
        let (uncertainty_cents, confidence, dsp_version) = (0.1, 0.9, DSP_VERSION);
        Measurement { key, f1_hz, b, uncertainty_cents, confidence, partials, chorus, dsp_version }
    }

    fn measure(db: &mut Db, piano: i64, cents: impl Fn(u8) -> f64) -> i64 {
        let run = db.start_run(piano, RunKind::Diagnosis, 440.0, "test").unwrap();
        for key in KeyIndex::all() {
            db.add_strike(run, None, &reading(key, cents(key.get())), 48_000, &[0.1]).unwrap();
        }
        db.finish_run(run).unwrap();
        run
    }

    fn since_of(db: &Db, piano: &Piano) -> Option<Since> {
        let (run, d) = last_diagnosis(db, piano).unwrap().unwrap();
        since(db, piano, run, &d).unwrap()
    }

    #[test]
    fn a_diagnosis_is_compared_with_the_last_known_state_of_each_key() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Db::open(dir.path()).unwrap();
        let profile = NewPiano {
            name: "Salon".into(),
            model: String::new(),
            notes: String::new(),
            a4_hz: 440.0,
            map: StringMap::default(),
        };
        let piano = Piano { id: db.add_piano(&profile).unwrap(), profile };
        measure(&mut db, piano.id, |_| -30.0);
        assert!(since_of(&db, &piano).is_none(), "nothing came before");

        let run = tune(&mut db, piano.id, |_, _| -30.0);
        // Key 45 was heard as a whole after tuning; key 46 was not.
        let whole = reading(KeyIndex::new(45).unwrap(), 0.0);
        db.add_strike(run, None, &whole, 48_000, &[0.1]).unwrap();
        measure(&mut db, piano.id, |k| if k == 45 || k == 70 { -42.0 } else { -32.0 });
        let s = since_of(&db, &piano).unwrap();
        let heard = |key| s.before.iter().find(|h| h.key.get() == key).map(|h| h.f1_hz);
        assert_eq!(heard(45), Some(whole.f1_hz));
        assert_eq!(heard(46), None, "its pitch before tuning says nothing now");
        let fallen: Vec<_> = s.keys.fallen.iter().map(|f| (f.key.get(), f.string)).collect();
        assert_eq!(fallen, [(45, None), (70, None)]);
        assert!(s.strings.is_none(), "one tuning says nothing about strings");
    }

    #[test]
    fn a_string_is_named_only_when_it_was_measured_alone_twice() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Db::open(dir.path()).unwrap();
        let profile = NewPiano {
            name: "Salon".into(),
            model: String::new(),
            notes: String::new(),
            a4_hz: 440.0,
            map: StringMap::default(),
        };
        let piano = Piano { id: db.add_piano(&profile).unwrap(), profile };
        let first = tune(&mut db, piano.id, |_, _| -30.0);
        // After a stop nobody knows where the string was left.
        let key = KeyIndex::new(44).unwrap();
        let string = StringIndex::new(1).unwrap();
        let (target_hz, from_hz) = (400.0, Some(390.0));
        let stopped = Some(StopReason::NoResponse);
        let stop = Action { key, string, target_hz, from_hz, to_hz: from_hz, stopped };
        db.add_action(first, &stop).unwrap();
        tune(&mut db, piano.id, |k, s| if s == 1 && (k == 42 || k == 44) { -14.0 } else { -1.0 });
        let strings = strings_since(&db, &db.runs(piano.id).unwrap(), i64::MAX).unwrap().unwrap();
        let fallen: Vec<_> =
            strings.fallen.iter().map(|f| (f.key.get(), f.string.map(StringIndex::get))).collect();
        assert_eq!(fallen, [(42, Some(1))]);
        assert_eq!(strings.compared, 32);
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
