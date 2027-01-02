//! Pictures of settled states, without threads or a clock.
#![allow(clippy::unwrap_used)]

use eframe::egui::{Key, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use muzykant_app::{
    engine::{Event, Probe, ROWS_PER_S, Report, Row, Task},
    i18n,
    input::Source,
    keeper::Since,
    pad::Button,
    session::Session,
    signal::Cue,
    state::{Form, Intent, Screen, State},
    theme,
    update::{Update, Version},
    view,
    work::Work,
};
use muzykant_core::{
    KeyIndex, Measurement, Meter, MeterEvent, Request, StringIndex, TargetCurve,
    diagnosis::{Diagnosis, diagnose},
    display::{SpectrumRows, Zoom},
    drift::{Drift, Fallen, Heard, drift},
    job::{Job, Scope},
    mic::{Fault, Fitness, ForkReport, SpeakerReport},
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
fn right_pitch_with_strings_apart_is_not_in_tune() {
    let mut s = state(40);
    strike(&mut s, &[-9.0, 0.0, 9.0]);
    assert!(offset(&s).abs() < 2.0);
    let mut h = window(s);
    assert!(h.query_by_label(i18n::IN_TUNE).is_none());
    h.get_by_label(i18n::STRINGS_APART);
    h.snapshot("strings_apart");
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
    paced(&mut s, 11.0);
    let mut h = window(s);
    h.get_by_label(&i18n::time_left(49.0 * 11.0, true));
    h.get_by_label(&i18n::progress(38, 1, 88));
    h.snapshot("guide");
    for (label, _) in [(i18n::TAKE_BACK, 0), (i18n::SKIP, 0), (i18n::FINISH, 0)] {
        h.get_by_label(label).click();
        h.run();
    }
    assert_eq!(h.state().intents, [Intent::TakeBack, Intent::Skip, Intent::Finish]);
}

fn diagnosis() -> Box<Diagnosis> {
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
    Box::new(diagnose(&readings, &map, 440.0).unwrap())
}

#[test]
fn summary_gives_advice_and_reasons() {
    let mut s = state(49);
    s.screen = Screen::Summary;
    s.summary = Some(diagnosis());
    window(s).snapshot("summary");
}

#[test]
fn part_of_the_piano_can_be_chosen() {
    let mut s = state(49);
    s.screen = Screen::Checklist;
    s.form = Form::edit(&piano());
    s.summary = Some(diagnosis());
    s.checks = [true; i18n::CHECKLIST.len()];
    let mut h = window(s);
    h.get_by_label(i18n::JOB_WORST).click();
    h.run();
    h.get_by_label_contains("Klawisze: 10 ");
    h.snapshot("job_worst");
    // In a piano that is in tune there are no worst keys.
    h.state_mut().state.summary.as_mut().unwrap().keys.retain(|k| k.percent() < 1.0);
    h.run();
    h.get_by_label(i18n::JOB_EMPTY);
    h.get_by_label(i18n::START_TUNING).click();
    h.run();
    assert!(h.state().intents.is_empty());
    h.get_by_label(i18n::JOB_TEMPERAMENT).click();
    h.run();
    h.get_by_label(i18n::STRIP).click();
    h.run();
    assert_eq!(h.state().state.job, Job { scope: Scope::Temperament, strip: true });
    h.get_by_label(i18n::START_TUNING).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::StartTuning]);
}

#[test]
fn felt_strip_replaces_the_mutes() {
    let mut s = tuning(&[]);
    let job = Job { scope: Scope::Between(KeyIndex::A4, KeyIndex::A4), strip: true };
    s.work = Some(Work::new(piano(), 1, TargetCurve::typical(440.0), job, &[], &[]));
    let mut h = window(s);
    h.get_by_label_contains(i18n::ON_STRIP);
    let work = h.state_mut().state.work.as_mut().unwrap();
    work.confirm();
    work.on_onset();
    work.on_strike(Some(work.target_hz())).unwrap();
    h.run();
    h.get_by_label_contains(i18n::STRIP_OUT);
    h.snapshot("strip_out");
}

/// Tuning of A4, with the mutes confirmed.
fn tuning(strikes_cents: &[f64]) -> State {
    let mut s = state(49);
    let mut work = Work::new(piano(), 1, TargetCurve::typical(440.0), Job::default(), &[], &[]);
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
    s.form = Form::edit(&piano());
    s.summary = Some(diagnosis());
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
    // A foot may already be on its way down when the string stops answering.
    h.key_press(Key::PageDown);
    h.run();
    assert!(h.state().intents.is_empty());
    h.key_press(Key::Space);
    h.run();
    assert_eq!(h.state().intents, [Intent::Confirm]);
}

#[test]
fn a_pedal_confirms_the_mutes_and_repeats_the_signal() {
    for (next, back) in [
        (Key::PageDown, Key::PageUp),
        (Key::ArrowRight, Key::ArrowLeft),
        (Key::ArrowDown, Key::ArrowUp),
    ] {
        let mut h = window(tuning(&[0.2]));
        h.key_press(next);
        h.run();
        h.key_press(back);
        h.run();
        assert_eq!(h.state().intents, [Intent::Confirm, Intent::RepeatSignal]);
        // Nothing to confirm while a strike is awaited.
        h.state_mut().state.work.as_mut().unwrap().confirm();
        h.key_press(next);
        h.run();
        assert_eq!(h.state().intents.len(), 2);
    }
    let mut h = window(whole(&[-9.0, 0.0, 9.0]));
    h.key_press(Key::PageDown);
    h.run();
    assert_eq!(h.state().intents, [Intent::RedoKey]);
}

#[test]
fn signals_can_be_heard_before_the_work_and_turned_off() {
    let mut s = state(49);
    s.screen = Screen::Checklist;
    s.speaker_problem = Some(i18n::NO_SPEAKER.into());
    let mut h = window(s);
    h.get_by_label(i18n::NO_SPEAKER);
    h.get_by_label(i18n::cue(Cue::Stop).0).click();
    h.run();
    h.get_by_label(i18n::SIGNALS_ON).click();
    h.run();
    assert!(!h.state().state.settings.sounds);
    assert_eq!(h.state().intents, [Intent::Play(Cue::Stop), Intent::SaveSettings]);

    let mut h = window(tuning(&[]));
    h.key_press(Key::D);
    h.run();
    assert!(!h.state().state.settings.sounds);
    h.get_by_label(i18n::SOUNDS.1).click();
    h.run();
    assert!(h.state().state.settings.sounds);
    assert_eq!(h.state().intents, [Intent::SaveSettings, Intent::SaveSettings]);
}

#[test]
fn a_tuned_string_is_checked_with_firm_strikes() {
    let mut h = window(tuning(&[-6.0, 0.4]));
    h.get_by_label(i18n::STRIKE_FIRMLY);
    h.snapshot("action_hold");
    let h = window(tuning(&[-6.0, 0.4, -1.6]));
    h.get_by_label(i18n::TIGHTEN);
    h.get_by_label_contains("Struna sama przesunęła się");
}

/// All three strings of A4 are done, the mutes are out and the key is struck.
fn whole(strings_cents: &[f64]) -> State {
    let mut s = tuning(&[0.0]);
    let work = s.work.as_mut().unwrap();
    for _ in 0..2 {
        work.confirm();
        work.on_onset();
        work.on_strike(Some(work.target_hz())).unwrap();
    }
    s.set_sounding(3);
    if !strings_cents.is_empty() {
        s.work.as_mut().unwrap().confirm();
        strike(&mut s, strings_cents);
        let heard = s.settled.clone().unwrap();
        let work = s.work.as_mut().unwrap();
        work.on_onset();
        assert!(work.on_whole(&heard));
    }
    s
}

#[test]
fn a_finished_key_is_checked_without_mutes() {
    let mut h = window(whole(&[]));
    h.get_by_label(i18n::MUTES_OUT);
    h.key_press(Key::Space);
    h.run();
    assert_eq!(h.state().intents, [Intent::Confirm]);
}

#[test]
fn a_key_that_moved_is_tuned_again() {
    let mut h = window(whole(&[-9.0, 0.0, 9.0]));
    h.get_by_label(i18n::KEY_MOVED);
    h.snapshot("key_moved");
    h.key_press(Key::Space);
    h.run();
    assert_eq!(h.state().intents, [Intent::RedoKey]);
}

#[test]
fn a_key_that_passed_is_reported_with_the_next_one() {
    let mut h = window(whole(&[0.1, 0.0, -0.1]));
    h.get_by_label_contains("a¹ gotowy");
    h.snapshot("key_passed");
}

#[test]
fn next_string_waits_for_the_mutes() {
    let mut h = window(tuning(&[0.2]));
    h.get_by_label(i18n::MUTES_READY);
    h.snapshot("action_mutes");
}

/// Plays a short tune into the staff, the way the rows of the engine would.
fn tune(s: &mut State) {
    for (key, rows) in [(40, 60), (44, 50), (47, 50), (52, 70), (50, 40), (28, 60), (49, 40)] {
        s.flight.on_strike();
        for _ in 0..rows {
            s.flight.advance(KeyIndex::new(key));
        }
    }
}

#[test]
fn staff_shows_what_is_heard() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[-12.0]);
    tune(&mut s);
    let mut h = window(s);
    h.get_by_label(&format!("{}: a¹", i18n::HEARD));
    h.snapshot("staff");
}

#[test]
fn hidden_staff_gives_its_place_to_the_waterfall() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[-12.0]);
    tune(&mut s);
    let mut h = window(s);
    let heard = format!("{}: a¹", i18n::HEARD);
    h.key_press(Key::P);
    h.run();
    assert!(h.query_by_label(&heard).is_none());
    assert_eq!(h.state().intents, [Intent::SaveSettings]);
    h.snapshot("staff_hidden");
    // The tutorial still has something to point at.
    h.state_mut().state.tutorial = Some(muzykant_app::help::STAFF_STEP);
    assert_eq!(i18n::TUTORIAL_STEPS[muzykant_app::help::STAFF_STEP].0, "Pięciolinia");
    h.run();
    h.get_by_label(&heard);
    h.key_press(Key::Escape);
    h.run();
    h.key_press(Key::P);
    h.run();
    h.get_by_label(&heard);
}

#[test]
fn staff_hears_the_key_even_when_another_is_chosen() {
    let mut s = state(49);
    s.set_sounding(1);
    // The real chain, an octave below the chosen key.
    strike(&mut s, &[-1200.0]);
    assert_eq!(s.flight.last().map(KeyIndex::get), Some(37));
}

#[test]
fn letters_open_the_sheet_the_tutorial_and_the_grid() {
    let mut s = state(39);
    tune(&mut s);
    let mut h = window(s);
    h.key_press(Key::S);
    h.run();
    h.get_by_label(&i18n::sheet_title(KeyIndex::new(39).unwrap()));
    h.snapshot("sheet");
    h.key_press(Key::F);
    h.key_press(Key::Escape);
    h.run();
    assert!(!h.state().state.sheet && !h.state().state.grid);
    h.key_press(Key::I);
    h.run();
    for (title, _) in i18n::TUTORIAL_STEPS {
        assert!(h.query_all_by_label(title).count() > 0, "{title}");
        h.key_press(Key::ArrowRight);
        h.run();
    }
    assert_eq!(h.state().state.tutorial, None);
    assert!(h.state().intents.is_empty(), "arrows belonged to the tutorial");
}

#[test]
fn tutorial_points_at_the_waterfall() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[-12.0]);
    s.tutorial = Some(2);
    window(s).snapshot("tutorial");
}

#[test]
fn letters_typed_into_a_field_open_nothing() {
    let mut s = state(49);
    s.screen = Screen::Profile;
    s.form = Form::edit(&piano());
    let mut h = window(s);
    let name = h.get_by_role_and_label(eframe::egui::accesskit::Role::TextInput, i18n::PIANO_NAME);
    name.click();
    h.run();
    h.key_press(Key::S);
    h.key_press(Key::I);
    h.key_press(Key::P);
    h.run();
    assert!(!h.state().state.sheet && h.state().state.tutorial.is_none());
    assert!(!h.state().state.settings.staff_hidden);
}

#[test]
fn shorter_keyboard_fills_the_width() {
    let mut s = state(1);
    s.set_sounding(1);
    s.set_keyboard(muzykant_core::KeyRange::COMMON[4]);
    assert_eq!(s.key.get(), 16, "the chosen key has to exist");
    assert_eq!(s.neighbour(-1), None);
    s.select_key(KeyIndex::A4);
    s.set_sounding(1);
    strike(&mut s, &[8.0]);
    window(s).snapshot("keyboard_61");
}

#[test]
fn tutorial_offers_the_test_piano_instead_of_a_microphone() {
    let mut s = state(49);
    s.source = Source::DefaultMicrophone;
    s.tutorial = Some(0);
    let mut h = window(s);
    h.snapshot("tutorial_start");
    h.get_by_label(i18n::USE_TEST_PIANO).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::SelectSource(Source::Synth)]);
}

fn pad(h: &mut Harness<'static, Window>, buttons: &[Button]) {
    for button in buttons {
        h.state_mut().state.pad.push(*button);
        h.run();
        assert!(h.state().state.pad.is_empty());
    }
}

#[test]
fn a_pad_walks_over_the_keys_and_opens_the_diagnosis() {
    let mut h = window(state(49));
    pad(&mut h, &[Button::Right, Button::Left, Button::Up, Button::Down]);
    let key = |k| Intent::SelectKey(KeyIndex::new(k).unwrap());
    assert_eq!(h.state().intents, [key(50), key(48), key(61), key(37)]);
    pad(&mut h, &[Button::Y]);
    assert!(h.state().state.sheet);
    pad(&mut h, &[Button::B, Button::Menu]);
    assert!(!h.state().state.sheet);
    assert_eq!(h.state().intents[4..], [Intent::Show(Screen::Profile)]);
}

#[test]
fn a_pad_leads_through_the_tutorial() {
    let mut s = state(49);
    s.tutorial = Some(0);
    let mut h = window(s);
    pad(&mut h, &[Button::A, Button::Right, Button::Left]);
    assert_eq!(h.state().state.tutorial, Some(1));
    pad(&mut h, &[Button::B]);
    assert_eq!(h.state().state.tutorial, None);
    assert!(h.state().intents.is_empty());
}

#[test]
fn a_pad_steers_the_guided_pass() {
    let mut s = state(40);
    s.session = Some(Session::new(piano(), 1, &[], &[]));
    s.screen = Screen::Guide;
    let mut h = window(s);
    pad(&mut h, &[Button::X, Button::Y, Button::Menu]);
    assert_eq!(h.state().intents, [Intent::TakeBack, Intent::Skip, Intent::Finish]);
}

#[test]
fn a_pad_confirms_the_mutes_but_never_a_stop() {
    let mut h = window(tuning(&[0.2]));
    pad(&mut h, &[Button::A, Button::X, Button::Y]);
    let asked = [Intent::Confirm, Intent::RepeatSignal, Intent::SkipString];
    assert_eq!(h.state().intents, asked);
    // While a strike is awaited there is nothing to confirm, and the string must not change.
    h.state_mut().state.work.as_mut().unwrap().confirm();
    pad(&mut h, &[Button::A, Button::Left, Button::Right, Button::Up, Button::Down]);
    assert_eq!(h.state().intents.len(), 3);

    let mut h = window(whole(&[-9.0, 0.0, 9.0]));
    pad(&mut h, &[Button::A]);
    assert_eq!(h.state().intents, [Intent::RedoKey]);

    let mut h = window(tuning(&[-12.0, -12.0, -12.0]));
    h.get_by_label(i18n::STOP);
    pad(&mut h, &[Button::A, Button::Y, Button::B]);
    assert!(h.state().intents.is_empty());
    pad(&mut h, &[Button::X]);
    assert_eq!(h.state().intents, [Intent::RepeatSignal]);
}

/// Presses `down` until the field is reached.
fn walk_to(h: &mut Harness<'static, Window>, label: &str) {
    for _ in 0..40 {
        if h.get_by_label(label).is_focused() {
            break;
        }
        pad(h, &[Button::Down]);
    }
    assert!(h.get_by_label(label).is_focused(), "the pad cannot reach {label}");
}

#[test]
fn a_pad_fills_in_the_checklist_and_starts() {
    let mut s = state(49);
    s.screen = Screen::Checklist;
    s.form = Form::edit(&piano());
    s.summary = Some(diagnosis());
    s.pad_connected = true;
    let mut h = window(s);
    h.get_by_label(i18n::PAD_CONNECTED);
    walk_to(&mut h, i18n::JOB_WORST);
    pad(&mut h, &[Button::A]);
    walk_to(&mut h, i18n::JOB_WORST_COUNT);
    pad(&mut h, &[Button::Right, Button::Right, Button::Left]);
    assert_eq!(h.state().state.job.scope, Scope::Worst(11));
    for check in i18n::CHECKLIST {
        walk_to(&mut h, check);
        pad(&mut h, &[Button::A]);
    }
    assert!(h.state().state.checks.iter().all(|c| *c));
    walk_to(&mut h, i18n::START_TUNING);
    h.snapshot("pad_checklist");
    pad(&mut h, &[Button::A, Button::Up]);
    assert!(!h.get_by_label(i18n::START_TUNING).is_focused());
    pad(&mut h, &[Button::B]);
    assert_eq!(h.state().intents, [Intent::StartTuning, Intent::Show(Screen::Meter)]);
}

#[test]
fn b_closes_an_open_list_before_it_leaves_the_screen() {
    let mut s = state(49);
    s.screen = Screen::Profile;
    let mut h = window(s);
    h.get_by_role_and_label(eframe::egui::accesskit::Role::ComboBox, i18n::KEYBOARD).click();
    h.run();
    assert!(eframe::egui::Popup::is_any_open(&h.ctx));
    pad(&mut h, &[Button::B]);
    assert!(!eframe::egui::Popup::is_any_open(&h.ctx) && h.state().intents.is_empty());
    pad(&mut h, &[Button::B]);
    assert_eq!(h.state().intents, [Intent::Show(Screen::Meter)]);
}

#[test]
fn quick_presses_are_carried_out_one_by_one() {
    let mut h = window(state(49));
    h.state_mut().state.pad.extend([Button::Y, Button::B]);
    h.run();
    assert!(!h.state().state.sheet && h.state().state.pad.is_empty());
}

fn microphone(speaker: Option<Vec<Fault>>, fork: Option<Vec<Fault>>) -> State {
    let mut s = state(49);
    s.screen = Screen::Microphone;
    s.source = Source::DefaultMicrophone;
    s.mic.speaker = speaker.map(|faults| SpeakerReport {
        noise_db: -61.0,
        scale_db: [None, Some(22.0), Some(38.0), Some(41.0), Some(40.0), Some(35.0), Some(27.0)],
        step_db: Some(19.6),
        long_db: Some(-14.2),
        cents: Some(0.0),
        faults,
    });
    s.mic.fork = fork.map(|faults| ForkReport {
        hz: Some(440.25),
        cents: Some(1.0),
        fade_db_per_s: Some(3.2),
        faults,
    });
    s
}

#[test]
fn a_clean_fork_outweighs_the_speaker() {
    let long = Fault::LongTone(-14.2);
    let mut h = window(microphone(Some(vec![long]), Some(vec![])));
    h.get_by_label(i18n::mic_fitness(Fitness::SpeakerInDoubt));
    h.get_by_label(&i18n::mic_fault(long, false));
    h.get_by_label(i18n::MIC_CLEAN);
    h.snapshot("microphone");
}

#[test]
fn a_bad_microphone_is_named_and_every_fault_has_words() {
    let mut h = window(microphone(None, Some(vec![Fault::NotFading])));
    h.get_by_label(i18n::mic_fitness(Fitness::Bad));
    h.get_by_label(&i18n::mic_fault(Fault::NotFading, true));
    h.snapshot("microphone_bad");
}

#[test]
fn a_test_of_the_microphone_can_be_started_followed_and_given_up() {
    let mut h = window(microphone(None, None));
    h.get_by_label(i18n::MIC_SPEAKER_START).click();
    h.run();
    walk_to(&mut h, i18n::MIC_FORK_START);
    pad(&mut h, &[Button::A]);
    let (speaker, fork) = (Probe::Speaker, Probe::Fork(440.0));
    let started = [speaker, fork].map(|p| Intent::CheckMicrophone(Some(p)));
    assert_eq!(h.state().intents, started);

    let s = &mut h.state_mut().state;
    s.mic.running = Some((fork, 0.0));
    s.apply_event(Event::Checking(0.4));
    h.run();
    h.snapshot("microphone_running");
    h.get_by_label(i18n::MIC_SPEAKER_START).click();
    h.run();
    assert_eq!(h.state().intents.len(), 2, "one test at a time");
    h.get_by_label(i18n::MIC_STOP).click();
    h.run();
    assert_eq!(h.state().intents[2..], [Intent::CheckMicrophone(None)]);

    // The verdict on a test that was given up comes too late.
    let s = &mut h.state_mut().state;
    s.mic.running = None;
    let report = microphone(None, Some(vec![])).mic.fork.unwrap();
    s.apply_event(Event::Checked(Report::Fork(report)));
    assert!(s.mic.fork.is_none());
}

#[test]
fn a_wrong_reading_can_be_reported_once_there_is_one() {
    let mut s = state(49);
    s.set_sounding(1);
    strike(&mut s, &[-12.0]);
    let mut h = window(s);
    h.key_press(Key::Z);
    h.run();
    assert!(h.query_by_label(i18n::REPORT).is_none() && h.state().intents.is_empty());
    h.state_mut().state.can_report = true;
    h.run();
    h.snapshot("report");
    h.get_by_label(i18n::REPORT).click();
    h.run();
    h.key_press(Key::Z);
    h.run();
    pad(&mut h, &[Button::X]);
    assert_eq!(h.state().intents, [Intent::Report, Intent::Report, Intent::Report]);
}

#[test]
fn the_far_view_shows_every_order_large() {
    let mut h = window(tuning(&[-16.4, -12.0]));
    pad(&mut h, &[Button::Menu]);
    assert!(h.state().state.settings.far);
    assert_eq!(h.state().intents, [Intent::SaveSettings]);
    h.get_by_label(i18n::TIGHTEN);
    h.snapshot("far_tighten");
}

fn far(strikes: &[f64]) -> Harness<'static, Window> {
    let mut s = tuning(strikes);
    s.settings.far = true;
    window(s)
}

#[test]
fn the_far_view_shows_a_stop() {
    let mut h = far(&[-12.0, -12.0, -12.0]);
    h.get_by_label(i18n::STOP);
    h.snapshot("far_stop");
}

#[test]
fn the_far_view_takes_confirmation_and_can_be_left() {
    let mut h = far(&[0.2]);
    h.get_by_label(i18n::MUTES_READY).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::Confirm]);
    h.snapshot("far_mutes");
    h.key_press(Key::W);
    h.run();
    assert!(!h.state().state.settings.far);
}

#[test]
fn the_far_view_fits_a_small_window_and_gives_way_to_the_tutorial() {
    let mut s = whole(&[-9.0, 0.0, 9.0]);
    s.settings.far = true;
    s.notice = Some(i18n::NO_MICROPHONE.into());
    let mut h = window(s);
    h.set_size(vec2(900.0, 640.0));
    h.run();
    h.get_by_label(i18n::REDO_KEY);
    h.get_by_label(i18n::NO_MICROPHONE);
    h.snapshot("far_small");
    h.key_press(Key::I);
    h.run();
    assert!(h.query_by_label(i18n::TUTORIAL_STEPS[0].0).is_some());
}

/// Nothing in the bar may lie over anything else, even in the smallest window.
fn bar_is_clear(h: &mut Harness<'static, Window>) {
    use eframe::egui::accesskit::Role;
    for width in [900.0, 1368.0] {
        h.set_size(vec2(width, 640.0));
        h.run();
        let places: Vec<_> = h
            .query_all(egui_kittest::kittest::By::new().predicate(|n| {
                matches!(n.role(), Role::Button | Role::CheckBox | Role::ComboBox | Role::Label)
            }))
            .map(|n| n.rect())
            .filter(|r| r.bottom() < 60.0 && r.width() > 0.0)
            .collect();
        assert!(places.len() > 6, "{places:?}");
        for (i, a) in places.iter().enumerate() {
            assert!(a.right() <= width && a.left() >= 0.0, "{width}: {a:?}");
            for b in &places[i + 1..] {
                assert!(!a.shrink(0.5).intersects(b.shrink(0.5)), "{width}: {a:?} {b:?}");
            }
        }
    }
}

fn guided() -> State {
    let mut s = state(49);
    let done: Vec<_> = (1..=48).filter_map(KeyIndex::new).collect();
    s.session = Some(Session::new(piano(), 1, &done[4..], &done[..4]));
    s.last_saved = Some((done[47], -3.4));
    s.screen = Screen::Guide;
    s
}

#[test]
fn the_bar_fits_every_window() {
    bar_is_clear(&mut window(state(49)));
    let mut s = state(49);
    s.source = Source::Microphone("Mikrofon (Realtek High Definition Audio, wejście 2)".into());
    bar_is_clear(&mut window(s));
    bar_is_clear(&mut window(tuning(&[-16.4, -12.0])));
    let mut s = whole(&[-9.0, 0.0, 9.0]);
    paced(&mut s, 75.0);
    bar_is_clear(&mut window(s));
    let mut s = guided();
    paced(&mut s, 75.0);
    bar_is_clear(&mut window(s));
}

/// As if every step had taken this long.
fn paced(s: &mut State, each_s: f64) {
    for i in 0..6 {
        s.pace.step(f64::from(i) * each_s);
    }
}

#[test]
fn the_time_left_is_round_and_never_zero() {
    let all = [1.0, 539.0, 660.1, 3600.0, 16_050.0].map(|s| i18n::time_left(s, false));
    assert_eq!(all, ["ok. 1 min", "ok. 9 min", "ok. 15 min", "ok. 1 h", "ok. 4 h 30 min"]);
}

#[test]
fn the_light_theme_is_remembered() {
    let mut s = state(49);
    s.set_sounding(1);
    let mut h = window(s);
    h.key_press(Key::M);
    h.run();
    assert!(h.state().state.settings.light);
    assert_eq!(h.state().intents, [Intent::SaveSettings]);
    // The old picture is gone, because it had the old colours.
    strike(&mut h.state_mut().state, &[-12.0]);
    h.run();
    h.snapshot("light");
}

fn in_daylight(mut s: State, name: &str) {
    s.settings.light = true;
    window(s).snapshot(name);
}

#[test]
fn a_stop_stands_out_in_the_light_theme() {
    in_daylight(tuning(&[-12.0, -12.0, -12.0]), "light_stop");
}

#[test]
fn forms_follow_the_light_theme() {
    let mut s = state(49);
    s.summary = Some(diagnosis());
    s.screen = Screen::Summary;
    in_daylight(s, "light_summary");
}

#[test]
fn an_untested_microphone_is_mentioned_before_the_diagnosis() {
    let mut s = microphone(None, Some(Vec::new()));
    assert!(!s.remember_microphone(), "one test is not enough, and nobody knows which one it is");
    s.screen = Screen::Profile;
    s.form = Form::edit(&piano());
    s.microphone = Some("USB".into());
    let mut h = window(s);
    h.get_by_label(&i18n::mic_unknown("USB"));
    h.snapshot("profile_microphone");

    let state = &mut h.state_mut().state;
    let tested = microphone(Some(Vec::new()), Some(Vec::new()));
    (state.mic.speaker, state.mic.fork) = (tested.mic.speaker, tested.mic.fork);
    assert!(state.remember_microphone());
    h.run();
    h.get_by_label(&i18n::mic_known_good("USB"));
    // Another one plugged in, then the first again, without a new test.
    h.state_mut().state.microphone = Some("Laptop".into());
    h.run();
    h.get_by_label(&i18n::mic_unknown("Laptop"));
    let state = &mut h.state_mut().state;
    state.microphone = Some("USB".into());
    (state.mic.speaker, state.mic.fork) = (None, None);
    state.screen = Screen::Microphone;
    h.run();
    h.get_by_label(i18n::mic_last_time(true));
}

#[test]
fn the_end_of_tuning_shows_what_has_changed() {
    let mut s = tuning(&[]);
    s.summary = Some(diagnosis());
    assert!(s.close_work().is_some());
    assert_eq!(s.screen, Screen::Meter, "nothing was tuned");

    let (piano, d) = (piano(), diagnosis());
    let done: Vec<_> = (33..=45)
        .filter_map(KeyIndex::new)
        .flat_map(|key| (1..=3).filter_map(move |n| Some((key, StringIndex::new(n)?))))
        .map(|(key, n)| {
            let cents = 0.8 * f64::from(key.get()).sin();
            (key, n, shift_cents(d.curve.f1_hz(key), cents))
        })
        .collect();
    s.work = Some(Work::new(piano, 1, d.curve.clone(), Job::default(), &d.keys, &done));
    s.close_work().unwrap();
    assert_eq!(s.screen, Screen::Outcome);
    let mut h = window(s);
    h.hover_at(eframe::egui::pos2(560.0, 250.0));
    h.run();
    h.snapshot("outcome");
    h.set_size(vec2(900.0, 640.0));
    h.run();
    h.get_by_label(i18n::MEASURE_AGAIN).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::Show(Screen::Profile)]);
}

#[test]
fn the_summary_fits_a_small_window() {
    let mut s = state(49);
    s.screen = Screen::Summary;
    s.summary = Some(diagnosis());
    let mut h = window(s);
    h.set_size(vec2(900.0, 640.0));
    h.run();
    h.snapshot("summary_small");
    h.get_by_label(i18n::TUNING).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::PrepareTuning]);
}

#[test]
fn the_summary_says_what_has_fallen_since_the_last_time() {
    let mut s = state(49);
    s.screen = Screen::Summary;
    let d = diagnosis();
    let heard = |f1_hz, key| Heard { key, string: None, f1_hz };
    let now: Vec<_> = d.keys.iter().map(|k| heard(k.f1_hz, k.key)).collect();
    let before: Vec<_> = d
        .keys
        .iter()
        .map(|k| heard(shift_cents(k.f1_hz, if k.key.get() == 52 { 11.0 } else { 1.5 }), k.key))
        .collect();
    let keys = drift(&before, &now).unwrap();
    let (key, string) = (KeyIndex::A4, StringIndex::new(1));
    let fallen = vec![Fallen { key, string, cents: -8.2, around_cents: -0.6 }];
    let strings = Some(Drift { compared: 30, median_cents: -0.6, fallen });
    s.since = Some(Box::new(Since { days: 12, before, keys, strings }));
    s.summary = Some(d);
    let mut h = window(s);
    h.get_by_label_contains("struna 1 od lewej");
    h.get_by_label(i18n::FALLEN_HELP);
    h.snapshot("summary_since");
    let since = h.state_mut().state.since.as_mut().unwrap();
    (since.keys.fallen, since.strings) = (Vec::new(), None);
    h.run();
    h.get_by_label(i18n::NOTHING_FELL);
}

#[test]
fn a_new_version_is_looked_for_only_when_asked() {
    let mut s = state(49);
    assert!(!s.settings.check_updates, "no network without consent");
    s.screen = Screen::Profile;
    s.version = "0.2.0".into();
    let mut h = window(s);
    h.get_by_label(i18n::UPDATE_HELP);
    h.get_by_label(i18n::UPDATE_LOOK).click();
    h.run();
    h.get_by_label(i18n::UPDATE_ALWAYS).click();
    h.run();
    assert_eq!(h.state().intents, [Intent::LookForUpdate, Intent::SaveSettings]);
    assert!(h.state().state.settings.check_updates);

    let newer = Version::parse("v0.3.0").unwrap();
    h.state_mut().state.update = Update::Newer(newer);
    h.run();
    h.get_by_label(&i18n::update_newer("0.3.0"));
    h.snapshot("new_version");
    h.state_mut().state.update = Update::Looking;
    h.run();
    h.get_by_label(i18n::UPDATE_LOOK).click();
    h.run();
    assert_eq!(h.state().intents.len(), 2, "one question at a time");
}
