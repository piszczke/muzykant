//! Pictures of settled states, without threads or a clock.
#![allow(clippy::unwrap_used)]

use eframe::egui::{Key, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use muzykant_app::{
    engine::{Event, ROWS_PER_S, Row, Task},
    i18n,
    input::Source,
    state::{Intent, State},
    theme, view,
};
use muzykant_core::{
    KeyIndex, Meter, MeterEvent, Request,
    display::{SpectrumRows, Zoom},
    shift_cents,
};
use muzykant_synth::{Environment, Note, render};

const FS: f64 = 48e3;

struct Screen {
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

fn window(state: State) -> Harness<'static, Screen> {
    let mut h = Harness::builder()
        .with_size(vec2(1368.0, 912.0))
        .with_context_setup(theme::apply)
        .build_ui_state(
            |ui, s: &mut Screen| s.intents.extend(view::show(ui, &mut s.state)),
            Screen { state, intents: Vec::new() },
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
