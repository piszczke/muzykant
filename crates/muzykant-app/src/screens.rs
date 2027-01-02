//! Screens of the diagnosis: which piano, the bar over the guided pass, and the summary.

use crate::{
    i18n,
    input::Source,
    session::Session,
    signal::Cue,
    state::{Form, Intent, Screen, State},
    theme,
    view::{card, child, keyboard_picker, text},
    widgets,
    work::Work,
};
use eframe::egui::{self, DragValue, Rect, ScrollArea, TextEdit, Ui, pos2, vec2};
use muzykant_core::{
    KeyIndex,
    diagnosis::{Advice, Verdict},
    job::{Job, Scope, TEMPERAMENT},
    tuning::{Op, Order},
};

pub fn profile(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(theme::COLUMN);
        ui.add_space(theme::GAP);
        ui.label(text(i18n::PROFILE_TITLE, theme::VALUE, theme::TEXT));
        ui.label(text(i18n::PROFILE_HELP, theme::BODY, theme::MUTED));
        ui.add_space(theme::GAP);
        ui.horizontal_wrapped(|ui| {
            for p in &state.pianos {
                if ui.selectable_label(state.form.id == Some(p.id), &p.profile.name).clicked() {
                    state.form = Form::edit(p);
                }
            }
            if ui.selectable_label(state.form.id.is_none(), i18n::NEW_PIANO).clicked() {
                state.form = Form::new(state.curve.a4_hz);
                state.form.keys = state.map.keys;
            }
        });
        ui.add_space(theme::GAP);
        let form = &mut state.form;
        for (label, value) in [
            (i18n::PIANO_NAME, &mut form.name),
            (i18n::PIANO_MODEL, &mut form.model),
            (i18n::PIANO_NOTES, &mut form.notes),
        ] {
            let label = ui.label(text(label, theme::BODY, theme::MUTED));
            ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY)).labelled_by(label.id);
        }
        ui.add_space(theme::GAP);
        let a4 = DragValue::new(&mut form.a4_hz)
            .range(380.0..=480.0)
            .speed(0.1)
            .custom_formatter(|v, _| i18n::number(v, 1))
            .custom_parser(|s| s.replace(',', ".").trim().parse().ok());
        number(ui, i18n::PIANO_A4, a4);
        ui.add_space(theme::GAP);
        ui.horizontal(|ui| {
            let picker = keyboard_picker(ui, "profile keyboard", &mut form.keys);
            let label = ui.label(text(i18n::KEYBOARD, theme::BODY, theme::TEXT));
            picker.labelled_by(label.id);
        });
        ui.add_space(theme::GAP);
        ui.label(text(i18n::MAP_HELP, theme::BODY, theme::MUTED));
        for (label, value) in [
            (i18n::MAP_TWO, &mut form.two),
            (i18n::MAP_THREE, &mut form.three),
            (i18n::MAP_PLAIN, &mut form.plain),
        ] {
            let label = i18n::from_key(label, *value);
            number(ui, &label, DragValue::new(value).range(1..=88).speed(0.1));
        }
        ui.add_space(theme::GAP);
        if let Some(notice) = &state.notice {
            ui.label(text(notice, theme::BODY, theme::HIGH));
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(state.form.is_complete(), egui::Button::new(i18n::BEGIN)).clicked() {
                intents.push(Intent::Begin);
            }
            if ui.add_enabled(state.form.id.is_some(), egui::Button::new(i18n::TUNING)).clicked() {
                intents.push(Intent::PrepareTuning);
            }
            if ui.button(i18n::MIC_TEST).clicked() {
                intents.push(Intent::Show(Screen::Microphone));
            }
        });
    });
}

fn number(ui: &mut Ui, label: &str, value: DragValue<'_>) {
    ui.horizontal(|ui| {
        let value = ui.add(value);
        let label = ui.label(text(label, theme::BODY, theme::TEXT));
        value.labelled_by(label.id);
    });
}

pub fn guide_bar(ui: &mut Ui, state: &State, session: &Session, intents: &mut Vec<Intent>) {
    let progress = i18n::progress(session.done(), session.skipped(), session.range().count());
    ui.label(text(progress, theme::BODY, theme::TEXT));
    for (label, intent) in [
        (i18n::TAKE_BACK, Intent::TakeBack),
        (i18n::SKIP, Intent::Skip),
        (i18n::FINISH, Intent::Finish),
    ] {
        if ui.button(label).clicked() {
            intents.push(intent);
        }
    }
    if let Some((key, cents)) = state.last_saved {
        ui.label(text(i18n::saved(key, cents), theme::BODY, theme::MUTED));
    }
}

pub fn summary(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    let Some(d) = &state.summary else { return };
    let area = ui.max_rect();
    let keys = Rect::from_min_size(
        pos2(area.left(), area.top() + theme::GAP),
        vec2(area.width(), widgets::KEYBOARD_HEIGHT),
    );
    let mut offsets = [None; KeyIndex::COUNT];
    for k in &d.keys {
        offsets[k.key.slot()] = Some(k.offset_cents);
    }
    let range = state.map.keys;
    widgets::keyboard(ui, keys, range, None, None, &offsets);
    let top = keys.bottom() + theme::GAP;
    let middle = area.center().x;
    let bottom = area.bottom() - theme::GAP;
    let left = Rect::from_min_max(pos2(area.left(), top), pos2(middle - theme::GAP / 2.0, bottom));
    let right =
        Rect::from_min_max(pos2(middle + theme::GAP / 2.0, top), pos2(area.right(), bottom));
    card(ui, left, |ui| {
        let color = if d.advice == Advice::FineTuning { theme::IN_TUNE } else { theme::HIGH };
        ui.label(text(i18n::advice(d.advice), theme::VALUE, color));
        let reason = i18n::advice_reason(d.advice, d.median_offset_cents);
        ui.label(text(reason, theme::BODY, theme::TEXT));
        ui.add_space(theme::GAP);
        let score = format!("{}%", i18n::number(d.share(Verdict::InTolerance), 0));
        ui.label(text(score, theme::VERB, theme::TEXT));
        ui.label(text(i18n::IN_TOLERANCE, theme::BODY, theme::MUTED));
        let unclear = d.share(Verdict::Unclear);
        let shares = i18n::shares(d.share(Verdict::OutOfTolerance), unclear);
        ui.label(text(shares, theme::BODY, theme::TEXT));
        ui.label(text(i18n::measured_keys(d.keys.len(), range.count()), theme::BODY, theme::TEXT));
        if unclear > 0.0 {
            ui.label(text(i18n::UNCLEAR_HELP, theme::BODY, theme::MUTED));
        }
        if d.advice == Advice::FineTuning {
            ui.add_space(theme::GAP);
            if ui.button(i18n::TUNING).clicked() {
                intents.push(Intent::PrepareTuning);
            }
        }
    });
    card(ui, right, |ui| {
        ui.label(text(i18n::SUSPECTS, theme::VALUE, theme::TEXT));
        if d.suspects.is_empty() {
            ui.label(text(i18n::NO_SUSPECTS, theme::BODY, theme::MUTED));
        }
        let list = ui.available_rect_before_wrap();
        child(ui, list, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                for (key, why) in &d.suspects {
                    let line = format!("{}: {}", i18n::key_name(*key), i18n::suspicion(*why));
                    ui.label(text(line, theme::BODY, theme::TEXT));
                }
            });
        });
    });
}

pub fn checklist(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(theme::GAP);
        let strings = job(ui, state);
        ui.add_space(theme::GAP * 1.5);
        ui.columns(2, |sides| {
            // Columns stretch their text and buttons; a plain vertical layout does not.
            sides[0].vertical(|ui| {
                ui.set_max_width(ui.available_width() - theme::GAP);
                checks(ui, state, strings > 0, intents);
            });
            sides[1].vertical(|ui| signals(ui, state, intents));
        });
    });
}

fn signals(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    ui.label(text(i18n::SIGNALS_TITLE, theme::VALUE, theme::TEXT));
    let on = text(i18n::SIGNALS_ON, theme::BODY, theme::TEXT);
    if ui.checkbox(&mut state.settings.sounds, on).changed() {
        intents.push(Intent::SaveSettings);
    }
    ui.label(text(i18n::SIGNALS_HELP, theme::BODY, theme::MUTED));
    if let Some(problem) = &state.speaker_problem {
        ui.label(text(problem, theme::BODY, theme::HIGH));
    }
    egui::Grid::new("signals").num_columns(2).show(ui, |ui| {
        for cue in Cue::ALL {
            let (sound, meaning) = i18n::cue(cue);
            if ui.button(sound).clicked() {
                intents.push(Intent::Play(cue));
            }
            ui.label(text(meaning, theme::BODY, theme::TEXT));
            ui.end_row();
        }
    });
    ui.label(text(i18n::PEDAL_HELP, theme::BODY, theme::MUTED));
    ui.label(text(i18n::PAD_HELP, theme::BODY, theme::MUTED));
    let (pad, color) = if state.pad_connected {
        (i18n::PAD_CONNECTED, theme::IN_TUNE)
    } else {
        (i18n::PAD_MISSING, theme::MUTED)
    };
    ui.label(text(pad, theme::BODY, color));
}

/// Which keys to tune, shown on the keyboard. Returns how many strings that is.
fn job(ui: &mut Ui, state: &mut State) -> usize {
    let map = state.form.profile().map;
    let states = state.summary.as_ref().map_or(&[][..], |d| &d.keys);
    let keys = state.job.keys(&map, states);
    let strings = keys.iter().map(|k| usize::from(map.strings(*k))).sum();
    ui.label(text(i18n::JOB_TITLE, theme::VALUE, theme::TEXT));
    let (_, keyboard) = ui.allocate_space(vec2(ui.available_width(), widgets::KEYBOARD_HEIGHT));
    let mut offsets = [None; KeyIndex::COUNT];
    for k in states.iter().filter(|s| keys.contains(&s.key)) {
        offsets[k.key.slot()] = Some(k.offset_cents);
    }
    widgets::keyboard(ui, keyboard, map.keys, None, None, &offsets);
    let Job { scope, strip } = &mut state.job;
    ui.horizontal_wrapped(|ui| {
        let (from, to) = (map.keys.first(), map.keys.last());
        let named = |n| KeyIndex::new(n).unwrap_or(KeyIndex::A4);
        for (name, offer) in [
            (i18n::JOB_WHOLE, Scope::Whole),
            (i18n::JOB_TEMPERAMENT, Scope::Temperament),
            (i18n::JOB_WORST, Scope::Worst(10)),
            (i18n::JOB_BETWEEN, Scope::Between(named(TEMPERAMENT.0), named(TEMPERAMENT.1))),
        ] {
            let chosen = std::mem::discriminant(scope) == std::mem::discriminant(&offer);
            if ui.selectable_label(chosen, name).clicked() && !chosen {
                *scope = offer;
            }
        }
        match scope {
            Scope::Worst(n) => {
                let value = ui.add(DragValue::new(n).range(1..=KeyIndex::COUNT).speed(0.1));
                let label = ui.label(text(i18n::JOB_WORST_COUNT, theme::BODY, theme::TEXT));
                value.labelled_by(label.id);
            }
            Scope::Between(a, b) => {
                for (key, what) in [(a, i18n::JOB_FROM), (b, i18n::JOB_TO)] {
                    let mut n = key.get();
                    let range = from.get()..=to.get();
                    let value = ui.add(DragValue::new(&mut n).range(range).speed(0.1));
                    let label = ui.label(text(i18n::from_key(what, n), theme::BODY, theme::TEXT));
                    value.labelled_by(label.id);
                    *key = named(n);
                }
            }
            Scope::Whole | Scope::Temperament => {}
        }
    });
    let size = if strings == 0 { i18n::JOB_EMPTY.into() } else { i18n::job(keys.len(), strings) };
    ui.label(text(size, theme::BODY, theme::TEXT));
    let fits = !matches!(scope, Scope::Worst(_));
    ui.add_enabled(fits, egui::Checkbox::new(strip, text(i18n::STRIP, theme::BODY, theme::TEXT)));
    ui.label(text(i18n::STRIP_HELP, theme::BODY, theme::MUTED));
    strings
}

fn checks(ui: &mut Ui, state: &mut State, any: bool, intents: &mut Vec<Intent>) {
    ui.label(text(i18n::CHECKLIST_TITLE, theme::VALUE, theme::TEXT));
    ui.label(text(i18n::CHECKLIST_HELP, theme::BODY, theme::MUTED));
    ui.add_space(theme::GAP);
    for (label, checked) in i18n::CHECKLIST.iter().zip(&mut state.checks) {
        ui.checkbox(checked, text(*label, theme::BODY, theme::TEXT));
    }
    ui.add_space(theme::GAP);
    let ready = any && state.checks.iter().all(|c| *c);
    if ui.add_enabled(ready, egui::Button::new(i18n::START_TUNING)).clicked() {
        intents.push(Intent::StartTuning);
    }
}

pub fn tuning_bar(ui: &mut Ui, state: &State, work: &Work, intents: &mut Vec<Intent>) {
    let progress = i18n::strings_done(work.done(), work.total());
    ui.label(text(progress, theme::BODY, theme::TEXT));
    let skip = if work.is_whole() { i18n::SKIP_CHECK } else { i18n::SKIP_STRING };
    if work.key().is_some() && ui.button(skip).clicked() {
        intents.push(Intent::SkipString);
    }
    if ui.button(i18n::END_TUNING).clicked() {
        intents.push(Intent::EndTuning);
    }
    if state.source != Source::Synth {
        return;
    }
    if work.order().is_some() && ui.button(i18n::TEST_STRIKE).clicked() {
        intents.push(Intent::TestStrike);
    }
    if matches!(work.order(), Some(Order::Turn { .. })) && ui.button(i18n::TEST_TURN).clicked() {
        intents.push(Intent::TestTurn);
    }
}

/// The key with its mutes out. It names no string, because one microphone cannot tell.
fn whole(ui: &mut Ui, state: &State, work: &Work, intents: &mut Vec<Intent>) {
    let Some(key) = work.key() else { return };
    ui.label(text(i18n::whole_title(key), theme::VALUE, theme::TEXT));
    if let Some(check) = work.failed() {
        ui.label(text(i18n::KEY_MOVED, theme::VERB, theme::HIGH));
        ui.label(text(i18n::check(check), theme::VALUE, theme::TEXT));
        ui.label(text(i18n::KEY_MOVED_HELP, theme::BODY, theme::MUTED));
        if ui.button(i18n::REDO_KEY).clicked() {
            intents.push(Intent::RedoKey);
        }
    } else if work.order().is_none() {
        ui.label(text(i18n::MUTES_OUT, theme::ORDER, theme::TEXT));
        ui.label(text(i18n::WHOLE_HELP, theme::BODY, theme::MUTED));
        if ui.button(i18n::MUTES_ARE_OUT).clicked() {
            intents.push(Intent::Confirm);
        }
    } else {
        ui.label(text(i18n::STRIKE_ONLY, theme::ORDER, theme::TEXT));
        ui.label(text(i18n::WHOLE_HELP, theme::BODY, theme::MUTED));
    }
    if let Some(r) = state.rejection.filter(|_| work.order().is_some()) {
        ui.label(text(i18n::rejection(r), theme::BODY, theme::HIGH));
    }
}

/// One order at a time, readable with both hands on the lever.
pub fn action(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    let Some(work) = &state.work else { return };
    if work.is_whole() {
        return whole(ui, state, work, intents);
    }
    let Some(task) = work.task() else {
        ui.label(text(i18n::TUNING_DONE, theme::VERB, theme::IN_TUNE));
        ui.label(text(i18n::TUNING_DONE_HELP, theme::BODY, theme::TEXT));
        return;
    };
    let title = i18n::card_title(task.key, task.string, task.of);
    ui.label(text(title, theme::VALUE, theme::TEXT));
    let mutes = if work.is_on_strip() {
        i18n::ON_STRIP.into()
    } else {
        let mutes = i18n::mutes(&task.mutes(), task.of);
        if work.strip_comes_out() { format!("{} {mutes}", i18n::STRIP_OUT) } else { mutes }
    };
    let goal = if work.is_unison() { i18n::TO_UNISON } else { i18n::TO_CURVE };
    let (verb, color, detail, button) = match work.order() {
        None => {
            let verb =
                if task.of == 1 || work.is_on_strip() { i18n::PUT_LEVER } else { i18n::SET_MUTES };
            (verb, theme::TEXT, None, Some(i18n::MUTES_READY))
        }
        Some(Order::Strike | Order::Done) => (i18n::STRIKE_ONLY, theme::TEXT, None, None),
        Some(Order::Hold { strikes_left }) => {
            (i18n::STRIKE_FIRMLY, theme::IN_TUNE, Some(i18n::hold(strikes_left)), None)
        }
        Some(Order::Turn { op, step_cents, left_cents }) => {
            let (verb, color) = match op {
                Op::Tighten => (i18n::TIGHTEN, theme::LOW),
                Op::Loosen => (i18n::LOOSEN, theme::HIGH),
            };
            (verb, color, Some(i18n::step(step_cents, left_cents)), None)
        }
        Some(Order::Stop(reason)) => {
            let why = i18n::stop_reason(reason).to_owned();
            ui.label(text(i18n::STOP, theme::ORDER, theme::STOP));
            ui.label(text(why, theme::VALUE, theme::TEXT));
            if ui.button(i18n::PIN_CHECKED).clicked() {
                intents.push(Intent::Confirm);
            }
            return;
        }
    };
    ui.label(text(verb, theme::ORDER, color));
    if let Some(detail) = detail {
        ui.label(text(detail, theme::VALUE, theme::TEXT));
        let then = match work.order() {
            Some(Order::Hold { .. }) => i18n::HOLD_HELP,
            _ => i18n::THEN_STRIKE,
        };
        ui.label(text(then, theme::BODY, theme::TEXT));
    }
    if let Some(cents) = work.slipped_cents().filter(|_| work.order().is_some()) {
        ui.label(text(i18n::slipped(cents), theme::BODY, theme::HIGH));
    }
    if let Some(check) = work.passed() {
        ui.label(text(i18n::key_passed(check), theme::BODY, theme::IN_TUNE));
    }
    if let Some(r) = state.rejection.filter(|_| work.order().is_some()) {
        ui.label(text(i18n::rejection(r), theme::BODY, theme::HIGH));
    }
    ui.label(text(format!("{mutes} {goal}"), theme::BODY, theme::MUTED));
    if let Some(button) = button
        && ui.button(button).clicked()
    {
        intents.push(Intent::Confirm);
    }
}
