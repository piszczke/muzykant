//! Pictures of settled states, without threads or a clock.
#![allow(clippy::unwrap_used)]

use eframe::egui::{Key, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use muzykant_app::{
    engine::{Event, ROWS_PER_S, Row, Task},
    i18n,
    input::Source,
    session::Session,
    state::{Form, Intent, Screen, State},
    theme, view,
    work::Work,
};
use muzykant_core::{
    KeyIndex, Measurement, Meter, MeterEvent, Request, TargetCurve,
    diagnosis::diagnose,
    display::{SpectrumRows, Zoom},
    shift_cents,
};
use muzykant_store::Piano;
use muzykant_synth::{Environment, Note, render};

const FS: f64 = 48e3;

struct Window {
    state: State,
    intents: Vec<Intent>,
}

fn state(key: u8) -> State {
    State::new(KeyIndex::new(key).unwrap(), 440.0, Source::Synth)
}

/// Feeds one strike through the real meter; strings are given in cents from the target.
fn strike(state: &mut State, strings_cents: &[f64]) {
    let task: Task = state.task();
    let strings_hz = strings_cents.iter().map(|c| shift_cents(task.target_hz, *c)).collect();
    let b = state.curve.b(task.key);
    let note = Note { strings_hz, start_s: 0.2, ..Note::single(task.key.get(), 0.0, b) };
    let env = Environment { snr_db: Some(35.0), mic_low_cut_hz: 150.0, ..Default::default() };
    let sound = render(&[note], 2.8, &env);

    SpectrumRows::new(FS, ROWS_PER_S, 440.0).push(&sound, |r| state.apply_row(Row::Spectrum(r)));
    Zoom::new(FS, task.zoom_hz, 30.0).push(&sound, |r| state.apply_row(Row::Zoom(r)));
    let request = Request {
        key: task.key,
        expected_hz: task.target_hz,
        sounding: task.sounding,
        known_b: None,
    };
    let mut found = Vec::new();
    let mut meter = Meter::new(FS, request);
    meter.push(&sound, &mut found);
    meter.flush(&mut found);
    for e in found {
        state.apply_event(match e {
            MeterEvent::Onset => Event::Onset,
            MeterEvent::Live(r) => Event::Live(task.key, r),
            MeterEvent::Settled(result) => Event::Settled { task, result, audio: Vec::new() },
            // The picture shows the moment before the tone dies away.
            MeterEvent::Faded => continue,
        });
    }
    while state.needle.advance(0.1) {}
}

fn window(state: State) -> Harness<'static, Window> {
    let mut h = Harness::builder()
        .with_size(vec2(1368.0, 912.0))
        .with_context_setup(theme::apply)
        .build_ui_state(
            |ui, s: &mut Window| s.intents.extend(view::show(ui, &mut s.state)),
            Window { state, intents: Vec::new() },
        );
    h.run();
    h
}

fn offset(state: &State) -> f64 {
    state.reading.as_ref().unwrap().cents
}

#[test]
fn too_low() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[-12.0]);
    assert!((offset(&s) + 12.0).abs() < 0.3);
    let mut h = window(s);
    h.get_by_label(i18n::TOO_LOW);
    h.snapshot("too_low");
}

#[test]
fn in_tune() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[0.4]);
    let mut h = window(s);
    h.get_by_label(i18n::IN_TUNE);
    h.snapshot("in_tune");
}

#[test]
fn too_high_with_a_split_chorus() {
    let mut s = state(40);
    strike(&mut s, &[2.0, 12.0, 24.0]);
    let mut h = window(s);
    h.get_by_label(i18n::TOO_HIGH);
    h.snapshot("too_high_chorus");
}

#[test]
fn wrong_key_gives_a_reason_and_no_number() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[-1200.0]);
    assert!(s.reading.is_none() && s.offsets.iter().all(Option::is_none));
    let mut h = window(s);
    // On the card and under the needle.
    assert_eq!(h.get_all_by_label(i18n::NO_READING).count(), 2);
    h.snapshot("no_reading");
}

#[test]
fn missing_microphone_is_explained() {
    let mut s = state(49);
    s.source = Source::DefaultMicrophone;
    s.notice = Some(i18n::NO_MICROPHONE.into());
    let mut h = window(s);
    h.get_by_label(i18n::NO_MICROPHONE);
    h.snapshot("no_microphone");
}

#[test]
fn keys_and_buttons_ask_for_the_right_thing() {
    let mut h = window(state(49));
    h.key_press(Key::ArrowRight);
    h.run();
    h.get_by_label(i18n::PREVIOUS_KEY).click();
    h.run();
    h.get_by_label("2").click();
    h.run();
    let key = |k| Intent::SelectKey(KeyIndex::new(k).unwrap());
    assert_eq!(h.state().intents, [key(50), key(48), Intent::SetSounding(2)]);
}

fn piano() -> Piano {
    let mut form = Form::new(440.0);
    form.name = "Pianino w salonie".into();
    Piano { id: 1, profile: form.profile() }
}

#[test]
fn profile_asks_for_a_name_before_it_begins() {
    let mut s = state(49);
    s.screen = Screen::Profile;
    let mut h = window(s);
    h.get_by_label(i18n::BEGIN).click();
    h.run();
    assert!(h.state().intents.is_empty(), "no name yet");
    let state = &mut h.state_mut().state;
    state.pianos = vec![piano()];
    state.form = Form::edit(&piano());
    h.run();
    h.snapshot("profile");
    h.get_by_label(i18n::BEGIN).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::Begin]);
}

#[test]
fn guide_shows_progress_and_the_last_saved_key() {
    let mut s = state(40);
    let all: Vec<_> = KeyIndex::all().collect();
    let session = Session::new(piano(), 1, &all[..38], &all[38..39]);
    assert_eq!(session.current(), Some(s.key));
    s.screen = Screen::Guide;
    s.session = Some(session);
    for (i, key) in all[..38].iter().enumerate() {
        s.offsets[key.slot()] = Some(9.0 * (i as f64 * 0.4).sin() - 3.0);
    }
    s.last_saved = Some((all[37], -3.2));
    let mut h = window(s);
    h.get_by_label(&i18n::progress(38, 1));
    h.snapshot("guide");
    for (label, _) in [(i18n::TAKE_BACK, 0), (i18n::SKIP, 0), (i18n::FINISH, 0)] {
        h.get_by_label(label).click();
        h.run();
    }
    assert_eq!(h.state().intents, [Intent::TakeBack, Intent::Skip, Intent::Finish]);
}

#[test]
fn summary_gives_advice_and_reasons() {
    let map = piano().profile.map;
    let curve = TargetCurve::typical(440.0);
    let readings: Vec<Measurement> = KeyIndex::all()
        .filter(|k| k.get() != 87)
        .map(|key| {
            let cents = match key.get() {
                30 => 14.0,
                k => 6.0 * (f64::from(k) * 0.35).sin() - 1.0,
            };
            let f1_hz = shift_cents(curve.f1_hz(key), cents);
            let sounding = map.strings(key);
            let pitches_hz = match key.get() {
                55 => vec![shift_cents(f1_hz, -6.0), f1_hz, shift_cents(f1_hz, 5.0)],
                _ => Vec::new(),
            };
            Measurement {
                key,
                f1_hz,
                b: None,
                uncertainty_cents: 0.1,
                confidence: 0.9,
                partials: Vec::new(),
                chorus: muzykant_core::Chorus { sounding, pitches_hz, resolution_cents: 2.0 },
                dsp_version: muzykant_core::DSP_VERSION,
            }
        })
        .collect();
    let mut s = state(49);
    s.screen = Screen::Summary;
    s.summary = diagnose(&readings, &map, 440.0).map(Box::new);
    window(s).snapshot("summary");
}

/// Tuning of A4, with the mutes confirmed.
fn tuning(strikes_cents: &[f64]) -> State {
    let mut s = state(49);
    let mut work = Work::new(piano(), 1, TargetCurve::typical(440.0), &[]);
    work.go_to(KeyIndex::A4);
    work.confirm();
    s.screen = Screen::Tune;
    s.work = Some(work);
    s.set_sounding(1);
    for cents in strikes_cents {
        strike(&mut s, &[*cents]);
        let heard = s.settled.as_ref().map(|m| m.f1_hz);
        assert!(heard.is_some());
        let work = s.work.as_mut().unwrap();
        work.on_onset();
        work.on_strike(heard);
    }
    s
}

#[test]
fn checklist_must_be_complete() {
    let mut s = state(49);
    s.screen = Screen::Checklist;
    s.checks = [true, true, true, false, true];
    let mut h = window(s);
    h.get_by_label(i18n::START_TUNING).click();
    h.run();
    assert!(h.state().intents.is_empty());
    h.snapshot("checklist");
    h.get_by_label(i18n::CHECKLIST[3]).click();
    h.run();
    h.get_by_label(i18n::START_TUNING).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::StartTuning]);
}

#[test]
fn action_card_gives_one_order() {
    let mut h = window(tuning(&[-16.4, -12.0]));
    h.get_by_label(i18n::TIGHTEN);
    h.snapshot("action_tighten");
}

#[test]
fn stop_covers_the_order_until_confirmed() {
    let mut h = window(tuning(&[-12.0, -12.0, -12.0]));
    assert!(h.query_by_label(i18n::TIGHTEN).is_none());
    h.get_by_label(i18n::STOP);
    h.snapshot("action_stop");
    h.key_press(Key::Space);
    h.run();
    assert_eq!(h.state().intents, [Intent::Confirm]);
}

#[test]
fn next_string_waits_for_the_mutes() {
    let mut h = window(tuning(&[0.2]));
    h.get_by_label(i18n::MUTES_READY);
    h.snapshot("action_mutes");
}
