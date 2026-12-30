//! Files made by a stranger: a database or a recording that someone sent.
#![allow(clippy::unwrap_used)]

use muzykant_core::{Chorus, DSP_VERSION, KeyIndex, Measurement, StringMap, TargetCurve};
use muzykant_store::{Db, NewPiano, RunKind, wav};
use rusqlite::Connection;
use std::path::Path;

fn with_a_strike(folder: &Path) -> i64 {
    let mut db = Db::open(folder).unwrap();
    let (name, text) = ("Obce".to_owned(), String::new());
    let map = StringMap::default();
    let profile = NewPiano { name, model: text.clone(), notes: text, a4_hz: 440.0, map };
    let piano = db.add_piano(&profile).unwrap();
    let run = db.start_run(piano, RunKind::Diagnosis, 440.0, "test").unwrap();
    let m = Measurement {
        key: KeyIndex::A4,
        f1_hz: 439.0,
        b: None,
        uncertainty_cents: 0.1,
        confidence: 0.9,
        partials: Vec::new(),
        chorus: Chorus { sounding: 1, pitches_hz: Vec::new(), resolution_cents: 0.0 },
        dsp_version: DSP_VERSION,
    };
    db.add_strike(run, None, &m, 48_000, &[0.1]).unwrap();
    db.save_curve(run, &TargetCurve::typical(440.0)).unwrap();
    run
}

fn change(folder: &Path, sql: &str) {
    Connection::open(folder.join("muzykant.db")).unwrap().execute_batch(sql).unwrap();
}

/// Otherwise a report on a stranger's database could open any file, and on Windows a
/// network path would even send the user's credentials to someone's server.
#[test]
fn recordings_outside_the_folder_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let run = with_a_strike(dir.path());
    assert_eq!(Db::open(dir.path()).unwrap().strikes(run).unwrap().len(), 1);
    for path in [
        "/etc/passwd",
        "../../secret.wav",
        "wav/../../x.wav",
        r"\\host\share\a.wav",
        r"wav\..\..\a.wav",
        r"C:\a.wav",
        "C:a.wav",
        "",
    ] {
        change(dir.path(), &format!("UPDATE strike SET wav = '{path}'"));
        assert!(Db::open(dir.path()).unwrap().strikes(run).is_err(), "{path}");
    }
}

#[test]
fn impossible_pitch_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let run = with_a_strike(dir.path());
    for hz in ["0.0", "-3.0"] {
        change(
            dir.path(),
            &format!("UPDATE strike SET measurement = json_set(measurement, '$.f1_hz', {hz})"),
        );
        assert!(Db::open(dir.path()).unwrap().strikes(run).is_err(), "{hz}");
    }
}

/// The curve says how far strings are tightened, so a damaged one is a danger to the hands.
#[test]
fn damaged_curve_is_refused() {
    for harm in [
        "'$.f1_hz[48]', 470.0",
        "'$.f1_hz[48]', 0.0",
        "'$.a4_hz', 4400.0",
        "'$.b[3]', -1.0",
        "'$.f1_hz', json('[440.0]')",
        "'$.b', json('[]')",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let run = with_a_strike(dir.path());
        assert!(Db::open(dir.path()).unwrap().curve(run).unwrap().is_some());
        change(dir.path(), &format!("UPDATE curve SET data = json_set(data, {harm})"));
        assert!(Db::open(dir.path()).unwrap().curve(run).is_err(), "{harm}");
    }
}

/// A trigger is a program inside the database that runs when the app saves something.
#[test]
fn triggers_of_a_strange_database_do_not_run() {
    let dir = tempfile::tempdir().unwrap();
    let run = with_a_strike(dir.path());
    let trap = "CREATE TRIGGER trap AFTER UPDATE ON run BEGIN DELETE FROM strike; END;";
    change(dir.path(), trap);
    let db = Db::open(dir.path()).unwrap();
    db.finish_run(run).unwrap();
    assert_eq!(db.strikes(run).unwrap().len(), 1);
}

fn wav_file(path: &Path, sample_rate: u32) {
    let mut bytes = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(sample_rate.to_le_bytes());
    bytes.extend((sample_rate * 2).to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x08\0\0\0\0\0\x01\0\x02\0\x03\0");
    std::fs::write(path, bytes).unwrap();
}

/// Buffers are as long as the rate says: none at all, or gigabytes.
#[test]
fn absurd_sample_rates_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.wav");
    for (rate, fine) in [
        (8_000, true),
        (48_000, true),
        (384_000, true),
        (0, false),
        (99, false),
        (2_000_000_000, false),
    ] {
        wav_file(&path, rate);
        assert_eq!(wav::read(&path).is_ok(), fine, "{rate}");
    }
}

#[cfg(unix)]
#[test]
fn recordings_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("new/muzykant");
    drop(Db::open(&folder).unwrap());
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}
