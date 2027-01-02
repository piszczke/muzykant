//! The cheat sheet about the chosen key, and the tutorial that points at parts of the screen.

use crate::{
    i18n,
    input::Source,
    staff,
    state::{Intent, State},
    theme,
    view::{card, text},
};
use eframe::egui::{
    Align, Key, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use muzykant_core::cents_between;

const SHEET_WIDTH: f32 = 440.0;
const STEP_SIZE: eframe::egui::Vec2 = vec2(500.0, 236.0);

/// Where things are on the screen, for the tutorial to point at.
#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub header: Rect,
    pub spectrum: Rect,
    pub waterfall: Rect,
    pub keyboard: Rect,
    pub verdict: Rect,
    pub meter: Rect,
    pub chorus: Rect,
    pub staff: Rect,
}

/// The step about the staff shows it even when it is hidden.
pub const STAFF_STEP: usize = 7;

impl Places {
    fn of_step(&self, step: usize) -> Option<Rect> {
        [
            None,
            Some(self.spectrum),
            Some(self.waterfall),
            Some(self.keyboard),
            Some(self.verdict),
            Some(self.meter),
            Some(self.chorus),
            Some(self.staff),
            Some(self.header),
            Some(self.verdict),
            None,
        ][step.min(i18n::TUTORIAL_STEPS.len() - 1)]
    }
}

pub fn sheet(ui: &mut Ui, area: Rect, state: &mut State) {
    let width = SHEET_WIDTH.min(area.width());
    let rect = Rect::from_min_max(pos2(area.right() - width, area.top()), area.max);
    // Clicks must not fall through to the keyboard underneath.
    ui.interact(rect, ui.scope_id().with("sheet"), Sense::click_and_drag());
    let (key, curve) = (state.key, &state.curve);
    let target = curve.f1_hz(key);
    let mut close = false;
    card(ui, rect, |ui| {
        ui.horizontal(|ui| {
            ui.label(text(i18n::sheet_title(key), theme::VALUE, theme::text()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = ui.button(i18n::CLOSE).clicked();
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let line = |ui: &mut Ui, s: String| {
                ui.label(text(s, theme::BODY, theme::text()));
            };
            line(ui, i18n::sheet_names(key));
            let (_, picture) = ui.allocate_space(vec2(ui.available_width(), 150.0));
            staff::note(ui.painter(), picture.shrink2(vec2(60.0, 4.0)), key);
            line(
                ui,
                i18n::sheet_target(
                    target,
                    cents_between(target, key.equal_tempered_hz(curve.a4_hz)),
                ),
            );
            line(ui, i18n::sheet_strings(state.map.strings(key), state.map.is_wound(key)));
            line(ui, i18n::sheet_cent(target * (2f64.powf(1.0 / 1200.0) - 1.0)));
            if let Some(cents) = state.offsets[key.slot()] {
                line(ui, i18n::sheet_last(cents));
            }
            ui.add_space(theme::GAP * 0.5);
            ui.label(text(i18n::sheet_advice(key), theme::BODY, theme::spectrum_line()));
            ui.add_space(theme::GAP * 0.5);
            ui.label(text(i18n::SHEET_PARTIALS, theme::BODY, theme::muted()));
            for n in 1..=5 {
                let hz = curve.partial_hz(key, n);
                line(ui, i18n::sheet_partial(n, hz, cents_between(hz, target * f64::from(n))));
            }
            ui.add_space(theme::GAP * 0.5);
            ui.label(text(i18n::SHORTCUTS_TITLE, theme::BODY, theme::muted()));
            for (keys, what) in i18n::SHORTCUTS {
                line(ui, format!("{keys}: {what}"));
            }
        });
    });
    if close {
        state.sheet = false;
    }
}

/// Darkens everything but the part being explained. Nothing else can be clicked meanwhile.
pub fn tutorial(
    ui: &mut Ui,
    full: Rect,
    places: &Places,
    state: &mut State,
    intents: &mut Vec<Intent>,
) {
    let Some(step) = state.tutorial else { return };
    let last = i18n::TUTORIAL_STEPS.len() - 1;
    let (title, body) = i18n::TUTORIAL_STEPS[step.min(last)];
    ui.interact(full, ui.scope_id().with("tutorial"), Sense::click_and_drag());
    let shown = places.of_step(step).map(|r| r.expand(5.0).intersect(full));
    let hole = shown.unwrap_or(Rect::from_min_size(full.min, vec2(0.0, 0.0)));
    let p = ui.painter();
    for r in [
        Rect::from_min_max(full.min, pos2(full.right(), hole.top())),
        Rect::from_min_max(pos2(full.left(), hole.bottom()), full.max),
        Rect::from_min_max(pos2(full.left(), hole.top()), hole.left_bottom()),
        Rect::from_min_max(hole.right_top(), pos2(full.right(), hole.bottom())),
    ] {
        p.rect_filled(r, 0.0, theme::shade());
    }
    if shown.is_some() {
        p.rect_stroke(hole, 6.0, Stroke::new(2.0, theme::in_flight()), StrokeKind::Outside);
    }

    let size = STEP_SIZE.min(full.size() - vec2(20.0, 20.0));
    let below = hole.bottom() + theme::GAP;
    let above = hole.top() - theme::GAP - size.y;
    let top = match shown {
        Some(_) if below + size.y < full.bottom() => below,
        Some(_) if above > full.top() => above,
        _ => full.center().y - size.y / 2.0,
    };
    let centre = shown.map_or(full.center().x, |r| r.center().x);
    let left = (centre - size.x / 2.0).clamp(full.left() + 10.0, full.right() - size.x - 10.0);
    let mut go = ui.input(|i| {
        i32::from(i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Enter))
            - i32::from(i.key_pressed(Key::ArrowLeft))
    });
    let mut close = false;
    card(ui, Rect::from_min_size(pos2(left, top), size), |ui| {
        ui.label(text(title, theme::VALUE, theme::text()));
        ui.label(text(body, theme::BODY, theme::text()));
        if step == 0 && state.source != Source::Synth && ui.button(i18n::USE_TEST_PIANO).clicked() {
            intents.push(Intent::SelectSource(Source::Synth));
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                if step > 0 && ui.button(i18n::BACK_STEP).clicked() {
                    go = -1;
                }
                let next = if step == last { i18n::END_TUTORIAL } else { i18n::NEXT_STEP };
                if ui.button(next).clicked() {
                    go = 1;
                }
                close = step < last && ui.button(i18n::CLOSE).clicked();
                let progress = i18n::step_of(step + 1, last + 1);
                ui.label(text(progress, theme::SMALL, theme::muted()));
            });
        });
    });
    state.tutorial = match go {
        _ if close => None,
        1.. if step >= last => None,
        1.. => Some(step + 1),
        ..=-1 => Some(step.saturating_sub(1)),
        0 => Some(step),
    };
}
