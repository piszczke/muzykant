use crate::wav::{self, WavError};
use muzykant_core::tuning::StopReason;
use muzykant_core::{KeyIndex, Measurement, StringIndex, StringMap, TargetCurve};
use rusqlite::{Connection, OptionalExtension, Row, config::DbConfig, params, types::Type};
use rusqlite_migration::{M, Migrations};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Append only: a published migration never changes.
const STEPS: &[M<'static>] = &[
    M::up(include_str!("../migrations/0001_diagnosis.sql")),
    M::up(include_str!("../migrations/0002_action.sql")),
];
const MIGRATIONS: Migrations<'static> = Migrations::from_slice(STEPS);

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("database schema (made by a newer version?): {0}")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("cannot encode data: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Wav(#[from] WavError),
    #[error("files: {0}")]
    Io(#[from] std::io::Error),
}

type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone, Debug, PartialEq)]
pub struct NewPiano {
    pub name: String,
    pub model: String,
    pub notes: String,
    pub a4_hz: f64,
    pub map: StringMap,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piano {
    pub id: i64,
    pub profile: NewPiano,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    Diagnosis,
    PitchRaise,
    Fine,
    Verification,
}

impl RunKind {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Diagnosis, "diagnosis"),
        (Self::PitchRaise, "pitch_raise"),
        (Self::Fine, "fine"),
        (Self::Verification, "verification"),
    ];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(k, _)| *k == self).map_or("", |(_, n)| n)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub id: i64,
    pub piano_id: i64,
    pub kind: RunKind,
    pub a4_hz: f64,
    pub device: String,
    /// Seconds since 1970, UTC.
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredStrike {
    pub id: i64,
    /// `None` when the whole chorus sounded.
    pub string: Option<StringIndex>,
    pub measurement: Measurement,
    /// Absolute path of the recording.
    pub wav: PathBuf,
}

/// What became of one string during tuning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub key: KeyIndex,
    pub string: StringIndex,
    pub target_hz: f64,
    pub from_hz: Option<f64>,
    pub to_hz: Option<f64>,
    /// `None` when the string reached its target.
    pub stopped: Option<StopReason>,
}

const OUTCOMES: [(Option<StopReason>, &str); 6] = [
    (None, "done"),
    (Some(StopReason::NoResponse), "no_response"),
    (Some(StopReason::WrongWay), "wrong_way"),
    (Some(StopReason::TooHigh), "too_high"),
    (Some(StopReason::Blind), "blind"),
    (Some(StopReason::TooLow), "too_low"),
];

fn outcome_name(stopped: Option<StopReason>) -> &'static str {
    OUTCOMES.iter().find(|(o, _)| *o == stopped).map_or("", |(_, n)| n)
}

/// A folder with the database and the recordings next to it.
pub struct Db {
    conn: Connection,
    folder: PathBuf,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn bad_column(
    column: usize,
    e: impl Into<Box<dyn std::error::Error + Send + Sync>>,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, e.into())
}

/// Recordings may hold more than a piano, so on a shared computer they are for one user.
/// On Windows the folder of the user is private already.
fn create_private(folder: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Only what this app writes: `wav/…/….wav`. A database may come from someone else, and its
/// paths must not lead to other files or, on Windows, to someone's server.
fn is_own_recording(path: &str) -> bool {
    let plain = |part: &str| {
        !part.starts_with('.')
            && !part.is_empty()
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    path.starts_with("wav/") && path.ends_with(".wav") && path.split('/').all(plain)
}

impl Db {
    pub fn open(folder: &Path) -> Result<Self> {
        create_private(folder)?;
        let mut conn = Connection::open(folder.join("muzykant.db"))?;
        // The file is data. Nothing inside it may run or reach outside it (ADR 0010).
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
        conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
        conn.pragma_update(None, "cell_size_check", true)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // Every reading must survive a power cut, not only a crash.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        MIGRATIONS.to_latest(&mut conn)?;
        Ok(Self { conn, folder: folder.to_owned() })
    }

    pub fn add_piano(&self, p: &NewPiano) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO piano (name, model, notes, a4_hz, string_map, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![p.name, p.model, p.notes, p.a4_hz, serde_json::to_string(&p.map)?, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_piano(&self, p: &Piano) -> Result<()> {
        let n = &p.profile;
        self.conn.execute(
            "UPDATE piano SET name = ?2, model = ?3, notes = ?4, a4_hz = ?5, string_map = ?6
             WHERE id = ?1",
            params![p.id, n.name, n.model, n.notes, n.a4_hz, serde_json::to_string(&n.map)?],
        )?;
        Ok(())
    }

    pub fn pianos(&self) -> Result<Vec<Piano>> {
        let mut q = self
            .conn
            .prepare("SELECT id, name, model, notes, a4_hz, string_map FROM piano ORDER BY id")?;
        let rows = q.query_map([], |r| {
            let map: String = r.get(5)?;
            Ok(Piano {
                id: r.get(0)?,
                profile: NewPiano {
                    name: r.get(1)?,
                    model: r.get(2)?,
                    notes: r.get(3)?,
                    a4_hz: r.get(4)?,
                    map: serde_json::from_str(&map).map_err(|e| bad_column(5, e))?,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn start_run(&self, piano_id: i64, kind: RunKind, a4_hz: f64, device: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO run (piano_id, kind, a4_hz, device, started_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![piano_id, kind.name(), a4_hz, device, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn finish_run(&self, run: i64) -> Result<()> {
        self.conn.execute("UPDATE run SET finished_at = ?2 WHERE id = ?1", params![run, now()])?;
        Ok(())
    }

    const RUN: &str = "SELECT id, piano_id, kind, a4_hz, device, started_at, finished_at FROM run";

    fn read_run(r: &Row<'_>) -> rusqlite::Result<Run> {
        let kind: String = r.get(2)?;
        let kind = RunKind::ALL
            .iter()
            .find(|(_, n)| *n == kind)
            .ok_or_else(|| bad_column(2, format!("unknown run kind {kind}")))?;
        Ok(Run {
            id: r.get(0)?,
            piano_id: r.get(1)?,
            kind: kind.0,
            a4_hz: r.get(3)?,
            device: r.get(4)?,
            started_at: r.get(5)?,
            finished_at: r.get(6)?,
        })
    }

    pub fn run(&self, id: i64) -> Result<Option<Run>> {
        let sql = format!("{} WHERE id = ?1", Self::RUN);
        Ok(self.conn.query_row(&sql, [id], Self::read_run).optional()?)
    }

    /// Oldest first.
    pub fn runs(&self, piano_id: i64) -> Result<Vec<Run>> {
        let mut q = self.conn.prepare(&format!("{} WHERE piano_id = ?1 ORDER BY id", Self::RUN))?;
        let rows = q.query_map([piano_id], Self::read_run)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The run of this kind to resume after a break.
    pub fn unfinished_run(&self, piano_id: i64, kind: RunKind) -> Result<Option<Run>> {
        let runs = self.runs(piano_id)?;
        Ok(runs.into_iter().rev().find(|r| r.kind == kind && r.finished_at.is_none()))
    }

    pub fn add_action(&self, run: i64, a: &Action) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO action (run_id, key, string, target_hz, from_hz, to_hz, outcome, made_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                run,
                a.key.get(),
                a.string.get(),
                a.target_hz,
                a.from_hz,
                a.to_hz,
                outcome_name(a.stopped),
                now()
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Oldest first.
    pub fn actions(&self, run: i64) -> Result<Vec<Action>> {
        let mut q = self.conn.prepare(
            "SELECT key, string, target_hz, from_hz, to_hz, outcome FROM action
             WHERE run_id = ?1 ORDER BY id",
        )?;
        let rows = q.query_map([run], |r| {
            let outcome: String = r.get(5)?;
            Ok(Action {
                key: KeyIndex::new(r.get(0)?).ok_or_else(|| bad_column(0, "key"))?,
                string: StringIndex::new(r.get(1)?).ok_or_else(|| bad_column(1, "string"))?,
                target_hz: r.get(2)?,
                from_hz: r.get(3)?,
                to_hz: r.get(4)?,
                stopped: OUTCOMES
                    .iter()
                    .find(|(_, n)| *n == outcome)
                    .ok_or_else(|| bad_column(5, format!("unknown outcome {outcome}")))?
                    .0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Saves the sound first and the reading second, so a crash in between can leave
    /// a spare file but never a reading without its recording.
    pub fn add_strike(
        &mut self,
        run: i64,
        string: Option<StringIndex>,
        m: &Measurement,
        sample_rate: u32,
        audio: &[f32],
    ) -> Result<i64> {
        let key = m.key.get();
        let tx = self.conn.transaction()?;
        let next: i64 =
            tx.query_row("SELECT coalesce(max(id), 0) + 1 FROM strike", [], |r| r.get(0))?;
        let relative = format!("wav/run-{run:04}/key-{key:02}-{next:06}.wav");
        let path = self.folder.join(&relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        wav::write(&path, sample_rate, audio)?;
        std::fs::OpenOptions::new().write(true).open(&path)?.sync_all()?;
        tx.execute(
            "INSERT INTO strike
             (id, run_id, key, string, f1_hz, confidence, dsp_version, measurement, wav, struck_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                next,
                run,
                key,
                string.map(|s| s.get()),
                m.f1_hz,
                m.confidence,
                m.dsp_version,
                serde_json::to_string(m)?,
                relative,
                now()
            ],
        )?;
        tx.execute("DELETE FROM skipped_key WHERE run_id = ?1 AND key = ?2", params![run, key])?;
        tx.commit()?;
        Ok(next)
    }

    /// Takes a strike back. The recording stays on disk.
    pub fn discard_strike(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE strike SET discarded = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Strikes that count, oldest first.
    pub fn strikes(&self, run: i64) -> Result<Vec<StoredStrike>> {
        let mut q = self.conn.prepare(
            "SELECT id, string, measurement, wav FROM strike
             WHERE run_id = ?1 AND discarded = 0 ORDER BY id",
        )?;
        let rows = q.query_map([run], |r| {
            let (string, json, wav): (Option<u8>, String, String) =
                (r.get(1)?, r.get(2)?, r.get(3)?);
            let measurement: Measurement =
                serde_json::from_str(&json).map_err(|e| bad_column(2, e))?;
            if measurement.f1_hz <= 0.0 {
                return Err(bad_column(2, "impossible pitch"));
            }
            if !is_own_recording(&wav) {
                return Err(bad_column(3, "recording outside the folder"));
            }
            Ok(StoredStrike {
                id: r.get(0)?,
                string: string.and_then(StringIndex::new),
                measurement,
                wav: self.folder.join(wav),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn skip_key(&self, run: i64, key: KeyIndex) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO skipped_key (run_id, key) VALUES (?1, ?2)",
            params![run, key.get()],
        )?;
        Ok(())
    }

    pub fn unskip_key(&self, run: i64, key: KeyIndex) -> Result<()> {
        self.conn.execute(
            "DELETE FROM skipped_key WHERE run_id = ?1 AND key = ?2",
            params![run, key.get()],
        )?;
        Ok(())
    }

    pub fn skipped_keys(&self, run: i64) -> Result<Vec<KeyIndex>> {
        let mut q =
            self.conn.prepare("SELECT key FROM skipped_key WHERE run_id = ?1 ORDER BY key")?;
        let rows = q.query_map([run], |r| r.get::<_, u8>(0))?;
        let keys: Vec<u8> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(keys.into_iter().filter_map(KeyIndex::new).collect())
    }

    pub fn save_curve(&self, run: i64, curve: &TargetCurve) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO curve (run_id, version, data, made_at) VALUES (?1, ?2, ?3, ?4)",
            params![run, curve.version, serde_json::to_string(curve)?, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Latest curve made from this run.
    pub fn curve(&self, run: i64) -> Result<Option<TargetCurve>> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT data FROM curve WHERE run_id = ?1 ORDER BY id DESC LIMIT 1",
                [run],
                |r| r.get(0),
            )
            .optional()?;
        Ok(json.map(|j| serde_json::from_str(&j)).transpose()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muzykant_core::{Chorus, DSP_VERSION, Partial};

    fn piano() -> NewPiano {
        let mut map = StringMap::default();
        map.set_strings(KeyIndex::A4, 2);
        NewPiano {
            name: "Salon".into(),
            model: "Calisia".into(),
            notes: String::new(),
            a4_hz: 440.0,
            map,
        }
    }

    fn reading(key: u8, f1_hz: f64) -> Measurement {
        Measurement {
            key: KeyIndex::new(key).unwrap(),
            f1_hz,
            b: Some(7.123_456_789e-4),
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: vec![Partial { n: 1, hz: f1_hz, snr_db: 30.0 }],
            chorus: Chorus { sounding: 2, pitches_hz: vec![f1_hz, 441.1], resolution_cents: 1.0 },
            dsp_version: DSP_VERSION,
        }
    }

    #[test]
    fn migrations_are_valid_from_scratch() {
        MIGRATIONS.validate().unwrap();
    }

    #[test]
    fn everything_is_still_there_after_the_process_dies() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Db::open(dir.path()).unwrap();
        let p = db.add_piano(&piano()).unwrap();
        let run = db.start_run(p, RunKind::Diagnosis, 440.0, "test").unwrap();
        let m = reading(49, 439.123_456_789_012);
        db.add_strike(run, StringIndex::new(2), &m, 48_000, &[0.25, -0.5]).unwrap();
        db.skip_key(run, KeyIndex::FIRST).unwrap();
        db.save_curve(run, &TargetCurve::typical(440.0)).unwrap();
        // No tidy shutdown.
        std::mem::forget(db);

        let db = Db::open(dir.path()).unwrap();
        assert_eq!(db.pianos().unwrap(), [Piano { id: p, profile: piano() }]);
        assert_eq!(db.unfinished_run(p, RunKind::Diagnosis).unwrap().unwrap().id, run);
        assert_eq!(db.unfinished_run(p, RunKind::Fine).unwrap(), None);
        let strikes = db.strikes(run).unwrap();
        assert_eq!(strikes.len(), 1);
        assert_eq!(strikes[0].measurement, m);
        assert_eq!(strikes[0].string, StringIndex::new(2));
        assert_eq!(wav::read(&strikes[0].wav).unwrap().samples, [0.25, -0.5]);
        assert_eq!(db.skipped_keys(run).unwrap(), [KeyIndex::FIRST]);
        assert_eq!(db.curve(run).unwrap(), Some(TargetCurve::typical(440.0)));
        db.finish_run(run).unwrap();
        assert_eq!(db.unfinished_run(p, RunKind::Diagnosis).unwrap(), None);
    }

    #[test]
    fn database_of_the_first_version_is_upgraded_with_its_data() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = Connection::open(dir.path().join("muzykant.db")).unwrap();
        MIGRATIONS.to_version(&mut conn, 1).unwrap();
        let old = Db { conn, folder: dir.path().into() };
        let p = old.add_piano(&piano()).unwrap();
        let run = old.start_run(p, RunKind::Fine, 440.0, "test").unwrap();
        drop(old);

        let db = Db::open(dir.path()).unwrap();
        assert_eq!(db.unfinished_run(p, RunKind::Fine).unwrap().unwrap().id, run);
        let string = StringIndex::new(2).unwrap();
        let done = Action {
            key: KeyIndex::A4,
            string,
            target_hz: 440.0,
            from_hz: Some(438.0),
            to_hz: Some(440.1),
            stopped: None,
        };
        let all: Vec<_> = OUTCOMES.iter().map(|(o, _)| Action { stopped: *o, ..done }).collect();
        for a in &all {
            db.add_action(run, a).unwrap();
        }
        assert_eq!(db.actions(run).unwrap(), all);
        assert!(db.add_action(run, &Action { to_hz: None, ..done }).is_err(), "done, but unread");
        assert!(db.add_action(run, &Action { to_hz: Some(0.0), ..done }).is_err());
    }

    #[test]
    fn discarded_strike_does_not_count_and_a_new_one_unskips_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Db::open(dir.path()).unwrap();
        let p = db.add_piano(&piano()).unwrap();
        let run = db.start_run(p, RunKind::Diagnosis, 440.0, "test").unwrap();
        db.skip_key(run, KeyIndex::A4).unwrap();
        let first = db.add_strike(run, None, &reading(49, 440.0), 48_000, &[0.1]).unwrap();
        assert!(db.skipped_keys(run).unwrap().is_empty());
        db.discard_strike(first).unwrap();
        let second = db.add_strike(run, None, &reading(49, 441.0), 48_000, &[0.2]).unwrap();
        let left = db.strikes(run).unwrap();
        assert_eq!(left.iter().map(|s| s.id).collect::<Vec<_>>(), [second]);
        assert_eq!(wav::read(&left[0].wav).unwrap().samples, [0.2], "recordings never overwrite");
    }

    /// The last line of defence for rule 3: no confident reading, no row.
    #[test]
    fn database_refuses_zero_and_unsure_readings() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Db::open(dir.path()).unwrap();
        let p = db.add_piano(&piano()).unwrap();
        let run = db.start_run(p, RunKind::Diagnosis, 440.0, "test").unwrap();
        let unsure = Measurement { confidence: 0.3, ..reading(49, 440.0) };
        for m in [reading(49, 0.0), unsure] {
            assert!(db.add_strike(run, None, &m, 48_000, &[0.1]).is_err());
        }
        assert!(db.strikes(run).unwrap().is_empty());
        assert!(db.add_strike(run + 1, None, &reading(49, 440.0), 48_000, &[0.1]).is_err());
    }

    #[test]
    fn database_from_a_newer_version_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        drop(Db::open(dir.path()).unwrap());
        let conn = Connection::open(dir.path().join("muzykant.db")).unwrap();
        conn.pragma_update(None, "user_version", 999).unwrap();
        assert!(matches!(Db::open(dir.path()), Err(StoreError::Migration(_))));
    }
}
