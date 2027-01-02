//! Screens of the diagnosis: which piano, the bar over the guided pass, and the summary.

use crate::{
    i18n,
    keeper::Since,
    session::Session,
    signal::Cue,
    state::{Form, Intent, Screen, State},
    theme,
    update::Update,
    view::{card, child, keyboard_picker, text},
    widgets::{self, Offsets},
    work::Work,
};
use eframe::egui::{self, Color32, DragValue, Rect, ScrollArea, TextEdit, Ui, pos2, vec2};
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
        ui.label(text(i18n::PROFILE_TITLE, theme::VALUE, theme::text()));
        ui.label(text(i18n::PROFILE_HELP, theme::BODY, theme::muted()));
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
            let label = ui.label(text(label, theme::BODY, theme::muted()));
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
            let picker = keyboard_picker(ui, "profile keyboard", 190.0, &mut form.keys);
            let label = ui.label(text(i18n::KEYBOARD, theme::BODY, theme::text()));
            picker.labelled_by(label.id);
        });
        ui.add_space(theme::GAP);
        ui.label(text(i18n::MAP_HELP, theme::BODY, theme::muted()));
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
            ui.label(text(notice, theme::BODY, theme::high()));
        }
        microphone_known(ui, state);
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
        ui.add_space(theme::GAP * 1.5);
        version(ui, state, intents);
    });
}

/// The app uses the network only here, and only when asked (ADR 0014).
fn version(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    ui.horizontal(|ui| {
        ui.label(text(i18n::version(&state.version), theme::BODY, theme::muted()));
        let free = state.update != Update::Looking;
        if ui.add_enabled(free, egui::Button::new(i18n::UPDATE_LOOK)).clicked() {
            intents.push(Intent::LookForUpdate);
        }
        let always = text(i18n::UPDATE_ALWAYS, theme::BODY, theme::text());
        if ui.checkbox(&mut state.settings.check_updates, always).changed() {
            intents.push(Intent::SaveSettings);
        }
    });
    let (line, color) = match &state.update {
        Update::Unknown => (i18n::UPDATE_HELP.into(), theme::muted()),
        Update::Looking => (i18n::UPDATE_LOOKING.into(), theme::muted()),
        Update::Latest => (i18n::UPDATE_LATEST.into(), theme::in_tune()),
        Update::Newer(v) => (i18n::update_newer(&v.to_string()), theme::text()),
        Update::Failed(why) => (i18n::update_failed(why), theme::high()),
    };
    ui.label(text(line, theme::BODY, color));
}

/// Advice only: the limits of the test have not met enough microphones to forbid anything.
fn microphone_known(ui: &mut Ui, state: &State) {
    let Some(name) = &state.microphone else { return };
    let (line, color) = match state.is_microphone_fit() {
        Some(true) => (i18n::mic_known_good(name), theme::muted()),
        Some(false) => (i18n::mic_known_bad(name), theme::high()),
        None => (i18n::mic_unknown(name), theme::high()),
    };
    ui.label(text(line, theme::BODY, color));
}

fn number(ui: &mut Ui, label: &str, value: DragValue<'_>) {
    ui.horizontal(|ui| {
        let value = ui.add(value);
        let label = ui.label(text(label, theme::BODY, theme::text()));
        value.labelled_by(label.id);
    });
}

pub fn guide_bar(
    ui: &mut Ui,
    state: &State,
    session: &Session,
    wide: bool,
    intents: &mut Vec<Intent>,
) {
    let progress = i18n::progress(session.done(), session.skipped(), session.range().count());
    done(ui, state, progress, session.left(), wide);
    for (label, intent) in [
        (i18n::TAKE_BACK, Intent::TakeBack),
        (i18n::SKIP, Intent::Skip),
        (i18n::FINISH, Intent::Finish),
    ] {
        if ui.button(label).clicked() {
            intents.push(intent);
        }
    }
    if let Some((key, cents)) = state.last_saved.filter(|_| wide) {
        ui.label(text(i18n::saved(key, cents), theme::BODY, theme::muted()));
    }
}

/// The keyboard and, in the same columns, the chart of offsets. Returns where they end.
fn keys_and_chart(
    ui: &mut Ui,
    state: &State,
    now: &Offsets,
    before: Option<&Offsets>,
    room_below: f32,
) -> f32 {
    let area = ui.max_rect();
    let keys = Rect::from_min_size(
        pos2(area.left(), area.top() + theme::GAP),
        vec2(area.width(), widgets::KEYBOARD_HEIGHT),
    );
    let range = state.map.keys;
    widgets::keyboard(ui, keys, range, None, None, now);
    let top = keys.bottom() + theme::GAP * 0.5;
    let height = (area.bottom() - top - room_below).clamp(100.0, 300.0);
    let chart = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), height));
    widgets::offsets_chart(ui, chart, range, now, before);
    chart.bottom()
}

pub fn outcome(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    let Some(o) = &state.outcome else { return };
    let area = ui.max_rect();
    let top = keys_and_chart(ui, state, &o.after, Some(&o.before), 260.0) + theme::GAP;
    let place =
        Rect::from_min_max(pos2(area.left(), top), pos2(area.right(), area.bottom() - theme::GAP));
    card(ui, place, |ui| {
        ui.label(text(i18n::OUTCOME_TITLE, theme::VALUE, theme::text()));
        let share = |all: &Offsets| {
            let known = all.iter().flatten().count();
            let good = all.iter().flatten().filter(|c| c.abs() <= theme::TOLERANCE_CENTS).count();
            good as f32 / known.max(1) as f32
        };
        let keys = o.after.iter().flatten().count();
        let line = i18n::outcome(keys, share(&o.before), share(&o.after));
        ui.label(text(line, theme::BODY, theme::text()));
        widgets::chart_legend(ui, i18n::AFTER, i18n::BEFORE);
        ui.add_space(theme::GAP);
        ui.label(text(i18n::OUTCOME_HELP, theme::BODY, theme::muted()));
        ui.add_space(theme::GAP);
        if ui.button(i18n::MEASURE_AGAIN).clicked() {
            intents.push(Intent::Show(Screen::Profile));
        }
    });
}

pub fn summary(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    let Some(d) = &state.summary else { return };
    let area = ui.max_rect();
    let mut offsets = [None; KeyIndex::COUNT];
    for k in &d.keys {
        offsets[k.key.slot()] = Some(k.offset_cents);
    }
    let range = state.map.keys;
    let before = state.since.as_ref().map(|s| {
        let mut before = [None; KeyIndex::COUNT];
        for h in &s.before {
            before[h.key.slot()] = Some(d.curve.offset_cents(h.key, h.f1_hz));
        }
        before
    });
    let top = keys_and_chart(ui, state, &offsets, before.as_ref(), 370.0) + theme::GAP;
    let middle = area.center().x;
    let bottom = area.bottom() - theme::GAP;
    let left = Rect::from_min_max(pos2(area.left(), top), pos2(middle - theme::GAP / 2.0, bottom));
    let right =
        Rect::from_min_max(pos2(middle + theme::GAP / 2.0, top), pos2(area.right(), bottom));
    card(ui, left, |ui| {
        let color = if d.advice == Advice::FineTuning { theme::in_tune() } else { theme::high() };
        ui.label(text(i18n::advice(d.advice), theme::VALUE, color));
        let reason = i18n::advice_reason(d.advice, d.median_offset_cents);
        ui.label(text(reason, theme::BODY, theme::text()));
        ui.add_space(theme::GAP);
        let score = format!("{}%", i18n::number(d.share(Verdict::InTolerance), 0));
        ui.label(text(score, theme::VERB, theme::text()));
        ui.label(text(i18n::IN_TOLERANCE, theme::BODY, theme::muted()));
        let unclear = d.share(Verdict::Unclear);
        let shares = i18n::shares(d.share(Verdict::OutOfTolerance), unclear);
        ui.label(text(shares, theme::BODY, theme::text()));
        ui.label(text(
            i18n::measured_keys(d.keys.len(), range.count()),
            theme::BODY,
            theme::text(),
        ));
        if unclear > 0.0 {
            ui.label(text(i18n::UNCLEAR_HELP, theme::BODY, theme::muted()));
        }
        if d.advice == Advice::FineTuning {
            ui.add_space(theme::GAP);
            if ui.button(i18n::TUNING).clicked() {
                intents.push(Intent::PrepareTuning);
            }
        }
    });
    card(ui, right, |ui| {
        let list = ui.available_rect_before_wrap();
        child(ui, list, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                if let Some(s) = &state.since {
                    changes(ui, s);
                    ui.add_space(theme::GAP);
                }
                ui.label(text(i18n::SUSPECTS, theme::VALUE, theme::text()));
                if d.suspects.is_empty() {
                    ui.label(text(i18n::NO_SUSPECTS, theme::BODY, theme::muted()));
                }
                for (key, why) in &d.suspects {
                    let line = format!("{}: {}", i18n::key_name(*key), i18n::suspicion(*why));
                    ui.label(text(line, theme::BODY, theme::text()));
                }
            });
        });
    });
}

/// What happened since the last time. A string is named only if it was heard alone.
fn changes(ui: &mut Ui, s: &Since) {
    ui.label(text(i18n::since(s.days), theme::VALUE, theme::text()));
    widgets::chart_legend(ui, i18n::NOW, i18n::EARLIER);
    ui.label(text(i18n::drifted(s.keys.median_cents), theme::BODY, theme::text()));
    let strings = s.strings.iter().flat_map(|d| &d.fallen);
    let mut any = false;
    for f in s.keys.fallen.iter().chain(strings) {
        ui.label(text(i18n::fallen(f), theme::BODY, theme::high()));
        any = true;
    }
    let help = if any { i18n::FALLEN_HELP } else { i18n::NOTHING_FELL };
    ui.label(text(help, theme::BODY, theme::muted()));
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
    ui.label(text(i18n::SIGNALS_TITLE, theme::VALUE, theme::text()));
    let on = text(i18n::SIGNALS_ON, theme::BODY, theme::text());
    if ui.checkbox(&mut state.settings.sounds, on).changed() {
        intents.push(Intent::SaveSettings);
    }
    ui.label(text(i18n::SIGNALS_HELP, theme::BODY, theme::muted()));
    if let Some(problem) = &state.speaker_problem {
        ui.label(text(problem, theme::BODY, theme::high()));
    }
    egui::Grid::new("signals").num_columns(2).show(ui, |ui| {
        for cue in Cue::ALL {
            let (sound, meaning) = i18n::cue(cue);
            if ui.button(sound).clicked() {
                intents.push(Intent::Play(cue));
            }
            ui.label(text(meaning, theme::BODY, theme::text()));
            ui.end_row();
        }
    });
    ui.label(text(i18n::PEDAL_HELP, theme::BODY, theme::muted()));
    ui.label(text(i18n::PAD_HELP, theme::BODY, theme::muted()));
    let (pad, color) = if state.pad_connected {
        (i18n::PAD_CONNECTED, theme::in_tune())
    } else {
        (i18n::PAD_MISSING, theme::muted())
    };
    ui.label(text(pad, theme::BODY, color));
}

/// Which keys to tune, shown on the keyboard. Returns how many strings that is.
fn job(ui: &mut Ui, state: &mut State) -> usize {
    let map = state.form.profile().map;
    let states = state.summary.as_ref().map_or(&[][..], |d| &d.keys);
    let keys = state.job.keys(&map, states);
    let strings = keys.iter().map(|k| usize::from(map.strings(*k))).sum();
    ui.label(text(i18n::JOB_TITLE, theme::VALUE, theme::text()));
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
                let label = ui.label(text(i18n::JOB_WORST_COUNT, theme::BODY, theme::text()));
                value.labelled_by(label.id);
            }
            Scope::Between(a, b) => {
                for (key, what) in [(a, i18n::JOB_FROM), (b, i18n::JOB_TO)] {
                    let mut n = key.get();
                    let range = from.get()..=to.get();
                    let value = ui.add(DragValue::new(&mut n).range(range).speed(0.1));
                    let label = ui.label(text(i18n::from_key(what, n), theme::BODY, theme::text()));
                    value.labelled_by(label.id);
                    *key = named(n);
                }
            }
            Scope::Whole | Scope::Temperament => {}
        }
    });
    let size = if strings == 0 { i18n::JOB_EMPTY.into() } else { i18n::job(keys.len(), strings) };
    ui.label(text(size, theme::BODY, theme::text()));
    let fits = !matches!(scope, Scope::Worst(_));
    ui.add_enabled(fits, egui::Checkbox::new(strip, text(i18n::STRIP, theme::BODY, theme::text())));
    ui.label(text(i18n::STRIP_HELP, theme::BODY, theme::muted()));
    strings
}

fn checks(ui: &mut Ui, state: &mut State, any: bool, intents: &mut Vec<Intent>) {
    ui.label(text(i18n::CHECKLIST_TITLE, theme::VALUE, theme::text()));
    ui.label(text(i18n::CHECKLIST_HELP, theme::BODY, theme::muted()));
    ui.add_space(theme::GAP);
    for (label, checked) in i18n::CHECKLIST.iter().zip(&mut state.checks) {
        ui.checkbox(checked, text(*label, theme::BODY, theme::text()));
    }
    ui.add_space(theme::GAP);
    let ready = any && state.checks.iter().all(|c| *c);
    if ui.add_enabled(ready, egui::Button::new(i18n::START_TUNING)).clicked() {
        intents.push(Intent::StartTuning);
    }
}

/// How much has been done, and below it how long the rest may take.
fn done(ui: &mut Ui, state: &State, progress: String, left: usize, wide: bool) {
    let progress = egui::Label::new(text(progress, theme::BODY, theme::text())).extend();
    let Some(time) = state.pace.left_s(left) else {
        ui.add(progress);
        return;
    };
    let layout = egui::Layout::top_down(egui::Align::Min);
    ui.allocate_ui_with_layout(vec2(0.0, 36.0), layout, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add(progress);
        let time = i18n::time_left(time, wide);
        ui.add(egui::Label::new(text(time, theme::SMALL, theme::muted())).extend());
    });
}

pub fn tuning_bar(ui: &mut Ui, state: &State, work: &Work, wide: bool, intents: &mut Vec<Intent>) {
    done(ui, state, i18n::strings_done(work.done(), work.total()), work.left(), wide);
    let skip = if work.is_whole() { i18n::SKIP_CHECK } else { i18n::SKIP_STRING };
    if work.key().is_some() && ui.button(skip).clicked() {
        intents.push(Intent::SkipString);
    }
    if ui.button(i18n::END_TUNING).clicked() {
        intents.push(Intent::EndTuning);
    }
}

/// What a hand would do to a real piano.
pub fn test_buttons(ui: &mut Ui, work: &Work, intents: &mut Vec<Intent>) {
    let turn = matches!(work.order(), Some(Order::Turn { .. }));
    for (name, offered, intent) in [
        (i18n::TEST_TURN, turn, Intent::TestTurn),
        (i18n::TEST_STRIKE, work.order().is_some(), Intent::TestStrike),
    ] {
        if offered && ui.small_button(text(name, theme::SMALL, theme::text())).clicked() {
            intents.push(intent);
        }
    }
}

/// What the card says, whatever its size.
struct Card {
    title: String,
    verb: String,
    verb_size: f32,
    color: Color32,
    /// How far, or why.
    detail: Option<String>,
    lines: Vec<(String, Color32)>,
    button: Option<(&'static str, Intent)>,
}

impl Card {
    fn new(title: String, verb: &str, color: Color32) -> Self {
        let (detail, lines, button) = (None, Vec::new(), None);
        Self { title, verb: verb.into(), verb_size: theme::ORDER, color, detail, lines, button }
    }

    fn show(self, ui: &mut Ui, intents: &mut Vec<Intent>) {
        if !self.title.is_empty() {
            ui.label(text(self.title, theme::VALUE, theme::text()));
        }
        ui.label(text(self.verb, self.verb_size, self.color));
        if let Some(detail) = self.detail {
            ui.label(text(detail, theme::VALUE, theme::text()));
        }
        for (line, color) in self.lines {
            ui.label(text(line, theme::BODY, color));
        }
        if let Some((name, intent)) = self.button
            && ui.button(name).clicked()
        {
            intents.push(intent);
        }
    }

    /// Readable from two metres. Long orders get smaller rather than wrapped, and a small
    /// window makes everything smaller, so that the button is never cut off.
    fn show_far(self, ui: &mut Ui, intents: &mut Vec<Intent>) {
        let scale = (ui.available_height() / theme::FAR_HEIGHT).min(1.0);
        let small = (theme::TITLE * scale).max(theme::BODY);
        ui.label(text(self.title, theme::VERB * scale, theme::text()));
        let font = theme::font(theme::FAR_ORDER);
        let drawn = ui.painter().layout_no_wrap(self.verb.clone(), font, self.color);
        let fits = (ui.available_width() / drawn.size().x).min(scale);
        ui.label(text(self.verb, theme::FAR_ORDER * fits, self.color));
        if let Some(detail) = self.detail {
            ui.label(text(detail, theme::ORDER * scale, theme::text()));
        }
        for (line, color) in self.lines {
            ui.label(text(line, small, color));
        }
        if let Some((name, intent)) = self.button
            && ui.button(text(name, small, theme::text())).clicked()
        {
            intents.push(intent);
        }
    }
}

/// The key with its mutes out. It names no string, because one microphone cannot tell.
fn whole(state: &State, work: &Work) -> Option<Card> {
    let title = i18n::whole_title(work.key()?);
    let mut card = if let Some(check) = work.failed() {
        let mut card = Card::new(title, i18n::KEY_MOVED, theme::high());
        card.verb_size = theme::VERB;
        card.detail = Some(i18n::check(check));
        card.lines.push((i18n::KEY_MOVED_HELP.into(), theme::muted()));
        card.button = Some((i18n::REDO_KEY, Intent::RedoKey));
        card
    } else if work.order().is_none() {
        let mut card = Card::new(title, i18n::MUTES_OUT, theme::text());
        card.lines.push((i18n::WHOLE_HELP.into(), theme::muted()));
        card.button = Some((i18n::MUTES_ARE_OUT, Intent::Confirm));
        card
    } else {
        let mut card = Card::new(title, i18n::STRIKE_ONLY, theme::text());
        card.lines.push((i18n::WHOLE_HELP.into(), theme::muted()));
        card
    };
    if let Some(r) = state.rejection.filter(|_| work.order().is_some()) {
        card.lines.push((i18n::rejection(r).into(), theme::high()));
    }
    Some(card)
}

/// One order at a time, readable with both hands on the lever.
fn card_of(state: &State) -> Option<Card> {
    let work = state.work.as_ref()?;
    if work.is_whole() {
        return whole(state, work);
    }
    let Some(task) = work.task() else {
        let mut card = Card::new(String::new(), i18n::TUNING_DONE, theme::in_tune());
        card.verb_size = theme::VERB;
        card.lines.push((i18n::TUNING_DONE_HELP.into(), theme::text()));
        return Some(card);
    };
    let title = i18n::card_title(task.key, task.string, task.of);
    let mut card = match work.order() {
        None => {
            let alone = task.of == 1 || work.is_on_strip();
            let verb = if alone { i18n::PUT_LEVER } else { i18n::SET_MUTES };
            let mut card = Card::new(title, verb, theme::text());
            card.button = Some((i18n::MUTES_READY, Intent::Confirm));
            card
        }
        Some(Order::Strike | Order::Done) => Card::new(title, i18n::STRIKE_ONLY, theme::text()),
        Some(Order::Hold { strikes_left }) => {
            let mut card = Card::new(title, i18n::STRIKE_FIRMLY, theme::in_tune());
            card.detail = Some(i18n::hold(strikes_left));
            card.lines.push((i18n::HOLD_HELP.into(), theme::text()));
            card
        }
        Some(Order::Turn { op, step_cents, left_cents }) => {
            let (verb, color) = match op {
                Op::Tighten => (i18n::TIGHTEN, theme::low()),
                Op::Loosen => (i18n::LOOSEN, theme::high()),
            };
            let mut card = Card::new(title, verb, color);
            card.detail = Some(i18n::step(step_cents, left_cents));
            card.lines.push((i18n::THEN_STRIKE.into(), theme::text()));
            card
        }
        Some(Order::Stop(reason)) => {
            let mut card = Card::new(title, i18n::STOP, theme::stop());
            card.detail = Some(i18n::stop_reason(reason).into());
            card.button = Some((i18n::PIN_CHECKED, Intent::Confirm));
            return Some(card);
        }
    };
    if let Some(cents) = work.slipped_cents().filter(|_| work.order().is_some()) {
        card.lines.push((i18n::slipped(cents), theme::high()));
    }
    if let Some(check) = work.passed() {
        card.lines.push((i18n::key_passed(check), theme::in_tune()));
    }
    if let Some(r) = state.rejection.filter(|_| work.order().is_some()) {
        card.lines.push((i18n::rejection(r).into(), theme::high()));
    }
    let mutes = if work.is_on_strip() {
        i18n::ON_STRIP.into()
    } else {
        let mutes = i18n::mutes(&task.mutes(), task.of);
        if work.strip_comes_out() { format!("{} {mutes}", i18n::STRIP_OUT) } else { mutes }
    };
    let goal = if work.is_unison() { i18n::TO_UNISON } else { i18n::TO_CURVE };
    card.lines.push((format!("{mutes} {goal}"), theme::muted()));
    Some(card)
}

pub fn action(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    if let Some(card) = card_of(state) {
        card.show(ui, intents);
    }
}

pub fn action_far(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    if let Some(card) = card_of(state) {
        card.show_far(ui, intents);
    }
}
