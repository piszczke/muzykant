//! The whole app with the virtual piano: sound, threads, database and window together.
#![allow(clippy::unwrap_used)]

use eframe::egui::{Key, accesskit::Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use muzykant_app::{
    app::{App, Options},
    i18n,
    input::Source,
};
use muzykant_core::{
    Chorus, DSP_VERSION, KeyIndex, Measurement, Meter, MeterEvent, Request, StringIndex, StringMap,
    TargetCurve, mic::Fitness, shift_cents, tuning::StopReason,
};
use muzykant_store::{Db, NewPiano, RunKind, Settings};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn open(folder: &Path) -> Harness<'static, App> {
    let options = Options {
        source: Source::Synth,
        key: KeyIndex::A4,
        a4_hz: 440.0,
        show_frame_time: false,
        silent: true,
        folder: folder.into(),
    };
    Harness::builder().with_size([1368.0, 912.0]).build_eframe(|cc| App::new(&cc.egui_ctx, options))
}

fn wait_for(h: &mut Harness<'static, App>, label: &str) {
    let start = Instant::now();
    while h.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "never saw: {label}");
        std::thread::sleep(Duration::from_millis(15));
        h.step();
    }
}

fn press(h: &mut Harness<'static, App>, label: &str) {
    wait_for(h, label);
    h.get_by_label(label).click();
    h.run_steps(3);
}

#[test]
fn guided_run_saves_keys_and_resumes_after_closing() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = open(dir.path());
    press(&mut h, i18n::DIAGNOSIS);
    let name = h.get_by_role_and_label(Role::TextInput, i18n::PIANO_NAME);
    name.click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, i18n::PIANO_NAME).type_text("Próbne");
    h.run_steps(3);
    press(&mut h, i18n::BEGIN);
    // The piano plays whatever key the app asks for.
    wait_for(&mut h, &i18n::progress(2, 0, 88));
    drop(h);

    let mut h = open(dir.path());
    press(&mut h, i18n::DIAGNOSIS);
    press(&mut h, "Próbne");
    press(&mut h, i18n::BEGIN);
    wait_for(&mut h, &i18n::progress(3, 0, 88));
    press(&mut h, i18n::FINISH);
    wait_for(&mut h, i18n::SUSPECTS);
}

/// A finished diagnosis of a piano that is a little flat.
fn diagnosed(folder: &Path) {
    let map = StringMap::default();
    let profile = NewPiano {
        name: "Próbne".into(),
        model: String::new(),
        notes: String::new(),
        a4_hz: 440.0,
        map: map.clone(),
    };
    let mut db = Db::open(folder).unwrap();
    let piano = db.add_piano(&profile).unwrap();
    let run = db.start_run(piano, RunKind::Diagnosis, 440.0, "test").unwrap();
    let curve = TargetCurve::typical(440.0);
    for key in KeyIndex::all() {
        let m = Measurement {
            key,
            f1_hz: shift_cents(curve.f1_hz(key), -5.0),
            b: None,
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: Vec::new(),
            chorus: Chorus {
                sounding: map.strings(key),
                pitches_hz: Vec::new(),
                resolution_cents: 2.0,
            },
            dsp_version: DSP_VERSION,
        };
        db.add_strike(run, None, &m, 48_000, &[0.1]).unwrap();
    }
    db.finish_run(run).unwrap();
}

fn go_to_tuning(h: &mut Harness<'static, App>) {
    go_to_tuning_of(h, i18n::JOB_WHOLE);
}

fn go_to_tuning_of(h: &mut Harness<'static, App>, job: &str) {
    press(h, i18n::DIAGNOSIS);
    press(h, "Próbne");
    press(h, i18n::TUNING);
    wait_for(h, i18n::CHECKLIST_TITLE);
    press(h, job);
    for item in i18n::CHECKLIST {
        press(h, item);
    }
    press(h, i18n::START_TUNING);
}

/// Does what the card says, once for each strike.
fn tune_until(h: &mut Harness<'static, App>, label: &str) {
    let start = Instant::now();
    while h.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "never got to: {label}");
        if h.query_by_label(i18n::TEST_TURN).is_some() {
            press(h, i18n::TEST_TURN);
        } else if h.query_by_label(i18n::STRIKE_FIRMLY).is_some() {
            press(h, i18n::TEST_STRIKE);
        }
        wait_for_reading(h);
    }
}

/// Until a while after the meter starts to follow the new strike. On a busy computer that may
/// take long, and the next strike would cut the reading off.
fn wait_for_reading(h: &mut Harness<'static, App>) {
    let meter = |h: &Harness<'static, App>| {
        h.query_by_label_contains(" Hz   ").and_then(|n| {
            let n = n.accesskit_node();
            n.value().or(n.label())
        })
    };
    let (start, before) = (Instant::now(), meter(h));
    let mut followed = None;
    while start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(15));
        h.step();
        if followed.is_none() && meter(h) != before {
            followed = Some(Instant::now());
        }
        let settled = followed.is_some_and(|f| f.elapsed() > Duration::from_millis(1100));
        if settled && start.elapsed() > Duration::from_millis(1600) {
            return;
        }
    }
}

#[test]
fn a_finished_key_is_heard_without_mutes_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    diagnosed(dir.path());
    let mut h = open(dir.path());
    go_to_tuning(&mut h);
    // The first key has two strings.
    press(&mut h, i18n::MUTES_READY);
    tune_until(&mut h, i18n::MUTES_READY);
    press(&mut h, i18n::MUTES_READY);
    tune_until(&mut h, i18n::MUTES_OUT);
    press(&mut h, i18n::MUTES_ARE_OUT);
    let next = KeyIndex::new(34).unwrap();
    wait_for(&mut h, &i18n::card_title(next, StringIndex::new(1).unwrap(), 2));
    assert!(h.query_by_label_contains("gotowy: ").is_some());
    drop(h);

    let db = Db::open(dir.path()).unwrap();
    let run = db.unfinished_run(1, RunKind::Fine).unwrap().unwrap();
    let strikes = db.strikes(run.id).unwrap();
    let strings: Vec<_> = strikes.iter().map(|s| s.string.map(StringIndex::get)).collect();
    assert_eq!(strings, [Some(1), Some(2), None]);
    assert_eq!(strikes[2].measurement.chorus.sounding, 2);
}

#[test]
fn a_string_is_tuned_saved_and_a_dead_pin_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    diagnosed(dir.path());
    let mut h = open(dir.path());
    go_to_tuning(&mut h);
    let total = StringMap::default();
    let total = KeyIndex::all().map(|k| usize::from(total.strings(k))).sum();
    wait_for(&mut h, &i18n::strings_done(0, total));
    press(&mut h, i18n::MUTES_READY);
    tune_until(&mut h, &i18n::strings_done(1, total));

    // The next string is struck again and again, but its pin is never turned.
    press(&mut h, i18n::MUTES_READY);
    wait_for(&mut h, i18n::TEST_TURN);
    // Two readings are enough for a stop. On a busy computer a reading may come so late that
    // the next strike cuts it off, so more strikes are allowed here.
    for _ in 0..6 {
        press(&mut h, i18n::TEST_STRIKE);
        let struck = Instant::now();
        while struck.elapsed() < Duration::from_millis(2500)
            && h.query_by_label(i18n::STOP).is_none()
        {
            std::thread::sleep(Duration::from_millis(15));
            h.step();
        }
        if h.query_by_label(i18n::STOP).is_some() {
            break;
        }
    }
    h.get_by_label(i18n::STOP);
    drop(h);

    let mut h = open(dir.path());
    go_to_tuning(&mut h);
    wait_for(&mut h, &i18n::strings_done(1, total));
    drop(h);
    let db = Db::open(dir.path()).unwrap();
    let run = db.unfinished_run(1, RunKind::Fine).unwrap().unwrap();
    let results: Vec<_> = db.actions(run.id).unwrap().iter().map(|a| a.stopped).collect();
    assert_eq!(results, [None, Some(StopReason::NoResponse)]);
}

#[test]
fn only_the_chosen_octave_is_tuned() {
    let dir = tempfile::tempdir().unwrap();
    diagnosed(dir.path());
    let mut h = open(dir.path());
    go_to_tuning_of(&mut h, i18n::JOB_TEMPERAMENT);
    let map = StringMap::default();
    let octave = (33..=45).filter_map(KeyIndex::new);
    let total = octave.map(|k| usize::from(map.strings(k))).sum();
    wait_for(&mut h, &i18n::strings_done(0, total));
    let title = |key, string, of| {
        i18n::card_title(KeyIndex::new(key).unwrap(), StringIndex::new(string).unwrap(), of)
    };
    wait_for(&mut h, &title(33, 1, map.strings(KeyIndex::new(33).unwrap())));
    // The lowest key of the job has no neighbour below.
    press(&mut h, i18n::PREVIOUS_KEY);
    h.get_by_label(&title(33, 1, map.strings(KeyIndex::new(33).unwrap())));
}

#[test]
fn hidden_staff_stays_hidden_after_closing() {
    let staff = |h: &Harness<'static, App>| h.query_by_label_contains(i18n::HEARD).is_some();
    let dir = tempfile::tempdir().unwrap();
    let mut h = open(dir.path());
    // The settings are read before the list of pianos, on another thread.
    press(&mut h, i18n::DIAGNOSIS);
    press(&mut h, i18n::BACK);
    assert!(staff(&h));
    h.key_press(Key::P);
    h.run_steps(3);
    assert!(!staff(&h));
    drop(h);
    let start = Instant::now();
    while !Settings::load(dir.path()).staff_hidden {
        assert!(start.elapsed() < Duration::from_secs(20), "never saved");
        std::thread::sleep(Duration::from_millis(15));
    }

    let mut h = open(dir.path());
    let start = Instant::now();
    while staff(&h) {
        assert!(start.elapsed() < Duration::from_secs(20), "the staff came back");
        std::thread::sleep(Duration::from_millis(15));
        h.step();
    }
}

/// Through the real chain: virtual microphone, ring, engine, verdict. It takes as long as
/// for the user, so the two tests are apart and run side by side.
fn test_microphone(source: Source, start: &str, expected: Fitness) -> Harness<'static, App> {
    let dir = tempfile::tempdir().unwrap();
    let options = Options {
        source,
        key: KeyIndex::A4,
        a4_hz: 440.0,
        show_frame_time: false,
        silent: true,
        folder: dir.path().into(),
    };
    let mut h = Harness::builder()
        .with_size([1368.0, 912.0])
        .build_eframe(|cc| App::new(&cc.egui_ctx, options));
    press(&mut h, i18n::DIAGNOSIS);
    press(&mut h, i18n::MIC_TEST);
    press(&mut h, start);
    wait_for(&mut h, i18n::MIC_STOP);
    wait_for(&mut h, i18n::MIC_CLEAN);
    h.get_by_label(i18n::mic_fitness(expected));
    h
}

#[test]
fn the_virtual_microphone_hears_the_speaker() {
    let mut h = test_microphone(Source::Synth, i18n::MIC_SPEAKER_START, Fitness::NeedsFork);
    // The meter works again afterwards.
    press(&mut h, i18n::BACK);
    wait_for(&mut h, i18n::DIAGNOSIS);
}

#[test]
fn a_fork_is_heard_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fork.wav");
    let sound = muzykant_synth::fork(440.0, 3.0, 0.5, 6.0, 1e-3, 48_000);
    muzykant_store::wav::write(&path, 48_000, &sound).unwrap();
    test_microphone(Source::File(path), i18n::MIC_FORK_START, Fitness::NeedsSpeaker);
}

#[test]
fn the_virtual_microphone_hears_a_fork() {
    test_microphone(Source::Synth, i18n::MIC_FORK_START, Fitness::NeedsSpeaker);
}

/// Recordings that have their description next to them, so they are complete.
fn reports(folder: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder.join("zgloszenia")).into_iter().flatten();
    let described = files.map(|f| f.unwrap().path()).filter(|p| p.extension().unwrap() == "json");
    described.map(|p| p.with_extension("wav")).collect()
}

#[test]
fn a_reported_reading_can_be_measured_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = open(dir.path());
    // On a busy computer a strike may be cut off. It can be reported too, but has no pitch.
    for n in 1..=8 {
        press(&mut h, i18n::REPORT);
        let start = Instant::now();
        while reports(dir.path()).len() < n {
            assert!(start.elapsed() < Duration::from_secs(20), "never saved");
            std::thread::sleep(Duration::from_millis(15));
            h.step();
        }
        for wav in reports(dir.path()) {
            let sound = muzykant_store::wav::read(&wav).unwrap();
            let request = Request::new(KeyIndex::A4, 440.0, 3);
            let mut meter = Meter::new(f64::from(sound.sample_rate), request);
            let mut found = Vec::new();
            meter.push(&sound.samples, &mut found);
            meter.flush(&mut found);
            if found.iter().any(|e| matches!(e, MeterEvent::Settled(Ok(_)))) {
                return;
            }
        }
    }
    panic!("no recording could be measured");
}
