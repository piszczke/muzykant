//! Screens of the diagnosis: which piano, the bar over the guided pass, and the summary.

use crate::{
    i18n,
    session::Session,
    state::{Form, Intent, State},
    theme,
    view::{card, child, text},
    widgets,
};
use eframe::egui::{self, DragValue, Rect, ScrollArea, TextEdit, Ui, pos2, vec2};
use muzykant_core::{
    KeyIndex,
    diagnosis::{Advice, Verdict},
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
        if ui.add_enabled(state.form.is_complete(), egui::Button::new(i18n::BEGIN)).clicked() {
            intents.push(Intent::Begin);
        }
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
    let progress = i18n::progress(session.done(), session.skipped());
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

pub fn summary(ui: &mut Ui, state: &State) {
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
    widgets::keyboard(ui, keys, None, &offsets);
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
        ui.label(text(i18n::measured_keys(d.keys.len()), theme::BODY, theme::TEXT));
        if unclear > 0.0 {
            ui.label(text(i18n::UNCLEAR_HELP, theme::BODY, theme::MUTED));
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
