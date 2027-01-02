//! Instruments drawn with the painter. They take plain values and compute no measurements.

use crate::{i18n, theme};
use eframe::egui::{
    Align2, Color32, ColorImage, Painter, Pos2, Rect, Response, RichText, Role, Sense, Shape,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2,
};
use muzykant_core::{
    KeyIndex, KeyRange,
    display::{COLUMNS, COLUMNS_PER_KEY, RANGE_DB, column_hz, hz_column},
};

/// Scrolling picture kept in a ring texture: one narrow upload per new row.
pub struct Waterfall {
    name: &'static str,
    columns: usize,
    rows: usize,
    texture: Option<TextureHandle>,
    head: usize,
    pending: Vec<Vec<f32>>,
    clear: bool,
}

impl Waterfall {
    pub fn new(name: &'static str, columns: usize, rows: usize) -> Self {
        Self { name, columns, rows, texture: None, head: 0, pending: Vec::new(), clear: false }
    }

    pub fn push(&mut self, levels: Vec<f32>) {
        // Hidden window: keep only what fits.
        if self.pending.len() == self.rows {
            self.pending.remove(0);
        }
        self.pending.push(levels);
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.clear = true;
    }

    /// Newest row at the top, falling down. `across` is the visible part of the width.
    pub fn show(&mut self, ui: &Ui, rect: Rect, across: (f32, f32)) {
        let blank = || ColorImage::filled([self.columns, self.rows], theme::background());
        let options = TextureOptions::LINEAR;
        let texture =
            self.texture.get_or_insert_with(|| ui.ctx().load_texture(self.name, blank(), options));
        if std::mem::take(&mut self.clear) {
            texture.set(blank(), options);
        }
        for row in self.pending.drain(..) {
            self.head = (self.head + self.rows - 1) % self.rows;
            let colors = row.iter().map(|v| theme::heat(*v)).collect();
            texture.set_partial(
                [0, self.head],
                ColorImage::new([self.columns, 1], colors),
                options,
            );
        }
        let h = self.head as f32 / self.rows as f32;
        // Half a texel, so that the seam does not blend with the oldest row.
        let edge = 0.5 / self.rows as f32;
        let split = rect.top() + rect.height() * (1.0 - h);
        let uv =
            |top: f32, bottom: f32| Rect::from_min_max(pos2(across.0, top), pos2(across.1, bottom));
        let p = ui.painter();
        p.image(
            texture.id(),
            Rect::from_min_max(rect.min, pos2(rect.right(), split)),
            uv(h + edge, 1.0 - edge),
            Color32::WHITE,
        );
        if self.head > 0 {
            p.image(
                texture.id(),
                Rect::from_min_max(pos2(rect.left(), split), rect.max),
                uv(edge, h - edge),
                Color32::WHITE,
            );
        }
    }
}

pub fn spectrum(p: &Painter, rect: Rect, levels: &[f32]) {
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, theme::line()));
    let step = rect.width() / levels.len() as f32;
    let at = |i: usize, v: f32| {
        pos2(rect.left() + (i as f32 + 0.5) * step, rect.bottom() - v * rect.height())
    };
    for (i, v) in levels.iter().enumerate().filter(|(_, v)| **v > 0.02) {
        let color = theme::heat(0.25 + v * 0.6).gamma_multiply(0.55);
        p.line_segment([at(i, 0.0), at(i, *v)], Stroke::new(step.max(1.0), color));
    }
    let line = levels.iter().enumerate().map(|(i, v)| at(i, *v)).collect();
    p.add(Shape::line(line, Stroke::new(1.5, theme::spectrum_line())));
}

/// Frequency across the picture: every column of sound lies over its key.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub rect: Rect,
    pub keys: KeyRange,
    pub a4_hz: f64,
}

impl Axis {
    fn first(&self) -> usize {
        self.keys.first().slot() * COLUMNS_PER_KEY
    }

    pub fn columns(&self) -> std::ops::Range<usize> {
        self.first()..self.first() + self.keys.count() * COLUMNS_PER_KEY
    }

    /// Part of the texture, 0–1.
    pub fn across(&self) -> (f32, f32) {
        let c = self.columns();
        (c.start as f32 / COLUMNS as f32, c.end as f32 / COLUMNS as f32)
    }

    pub fn x(&self, hz: f64) -> f32 {
        let c = self.columns();
        let t = (hz_column(hz, self.a4_hz) - c.start as f64) / c.len() as f64;
        self.rect.left() + t as f32 * self.rect.width()
    }

    /// Column and frequency at a place on the screen.
    fn at(&self, x: f32) -> (usize, f64) {
        let c = self.columns();
        let t = f64::from((x - self.rect.left()) / self.rect.width()).clamp(0.0, 1.0);
        let column = c.start as f64 + t * c.len() as f64;
        ((column as usize).min(c.end - 1), column_hz(column, self.a4_hz))
    }
}

/// Small text that stays readable over the picture.
fn tag(p: &Painter, at: Pos2, anchor: Align2, s: String, color: Color32) {
    let galley = p.layout_no_wrap(s, theme::font(theme::SMALL - 1.0), color);
    let r = anchor.anchor_size(at, galley.size());
    p.rect_filled(r.expand2(vec2(3.0, 0.0)), 3.0, theme::background().gamma_multiply(0.75));
    p.galley(r.min, galley, color);
}

/// Height in decibels. The marks move with the automatic gain, the numbers stay true.
pub fn db_scale(p: &Painter, rect: Rect, top_db: f32) {
    let y = |db: f32| rect.top() + (top_db - db) / RANGE_DB * rect.height();
    let mut db = (top_db / 10.0).floor() * 10.0;
    while db > top_db - RANGE_DB {
        let labelled = (db as i32) % 20 == 0;
        let alpha = if labelled { 0.35 } else { 0.15 };
        let line = Stroke::new(1.0, theme::muted().gamma_multiply(alpha));
        p.line_segment([pos2(rect.left(), y(db)), pos2(rect.right(), y(db))], line);
        // Not where half of the text would be cut off.
        if labelled && y(db) > rect.top() + 6.0 && y(db) < rect.bottom() - 6.0 {
            let at = pos2(rect.left() + 4.0, y(db));
            tag(p, at, Align2::LEFT_CENTER, i18n::db(f64::from(db)), theme::text());
        }
        db -= 10.0;
    }
}

pub fn frequency_grid(p: &Painter, axis: &Axis, rect: Rect) {
    for hz in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0] {
        let x = axis.x(hz);
        if x < rect.left() + 18.0 || x > rect.right() - 18.0 {
            continue;
        }
        let line = Stroke::new(1.0, theme::text().gamma_multiply(0.22));
        p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], line);
        tag(
            p,
            pos2(x, rect.bottom() - 9.0),
            Align2::CENTER_CENTER,
            i18n::hz_label(hz),
            theme::text(),
        );
    }
}

/// Frequency, nearest key and level under the mouse.
pub fn pointer_readout(ui: &Ui, axis: &Axis, rect: Rect, levels: &[f32], top_db: f32) {
    let Some(at) = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p)) else {
        return;
    };
    let (column, hz) = axis.at(at.x);
    let level = levels.get(column).copied().unwrap_or(0.0);
    let db = top_db - (1.0 - level) * RANGE_DB;
    let key = KeyIndex::new((column / COLUMNS_PER_KEY) as u8 + 1);
    let p = ui.painter();
    let line = Stroke::new(1.0, theme::in_flight().gamma_multiply(0.8));
    p.line_segment([pos2(at.x, rect.top()), pos2(at.x, rect.bottom())], line);
    let (anchor, dx) = if at.x > rect.center().x {
        (Align2::RIGHT_BOTTOM, -10.0)
    } else {
        (Align2::LEFT_BOTTOM, 10.0)
    };
    tag(p, at + vec2(dx, -4.0), anchor, i18n::under_pointer(hz, key, f64::from(db)), theme::text());
}

/// Offset of every key from the curve.
pub type Offsets = [Option<f64>; KeyIndex::COUNT];

/// The smallest round scale that holds every value.
fn chart_range(values: impl Iterator<Item = f64>) -> f64 {
    let most = values.fold(0.0, |a: f64, v| a.max(v.abs()));
    [5.0, 10.0, 20.0, 50.0].into_iter().find(|r| most <= *r).unwrap_or(100.0)
}

/// How far every key is from the curve, in the same columns as the keyboard above it.
/// Rings show an earlier state.
pub fn offsets_chart(ui: &Ui, rect: Rect, keys: KeyRange, now: &Offsets, before: Option<&Offsets>) {
    let p = ui.painter();
    let nothing = [None; KeyIndex::COUNT];
    let before = before.unwrap_or(&nothing);
    let of = |all: &Offsets, key: KeyIndex| all[key.slot()];
    let shown = keys.keys().flat_map(|k| [of(now, k), of(before, k)]).flatten();
    let range = chart_range(shown);
    let half = rect.height() * 0.5 - 8.0;
    let y = |cents: f64| rect.center().y - (cents / range).clamp(-1.0, 1.0) as f32 * half;
    let width = rect.width() / keys.count() as f32;
    let x = |key: KeyIndex| rect.left() + ((key.slot() - keys.first().slot()) as f32 + 0.5) * width;
    let band = Rect::from_min_max(
        pos2(rect.left(), y(theme::TOLERANCE_CENTS)),
        pos2(rect.right(), y(-theme::TOLERANCE_CENTS)),
    );
    p.rect_filled(band, 0.0, theme::in_tune().gamma_multiply(0.14));
    for part in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        let at = y(part * range);
        let color = if part == 0.0 { theme::muted() } else { theme::line() };
        p.line_segment([pos2(rect.left(), at), pos2(rect.right(), at)], Stroke::new(1.0, color));
    }
    for key in keys.keys() {
        if let Some(cents) = of(now, key) {
            let color = theme::offset_color(cents, theme::TOLERANCE_CENTS);
            let stem = [pos2(x(key), y(0.0)), pos2(x(key), y(cents))];
            p.line_segment(stem, Stroke::new(2.0, color));
            p.circle_filled(pos2(x(key), y(cents)), (width * 0.28).clamp(2.5, 4.0), color);
        }
        if let Some(cents) = of(before, key) {
            let ring = Stroke::new(1.5, theme::muted());
            p.circle_stroke(pos2(x(key), y(cents)), (width * 0.28).clamp(2.5, 4.0), ring);
        }
    }
    // Last, so that the marks do not cover them.
    for part in [-1.0, 1.0] {
        let cents = part * range;
        let label = i18n::cents_mark(cents);
        tag(p, pos2(rect.left() + 4.0, y(cents)), Align2::LEFT_CENTER, label, theme::text());
    }
    let Some(at) = ui.input(|i| i.pointer.hover_pos()).filter(|at| rect.contains(*at)) else {
        return;
    };
    let column = ((at.x - rect.left()) / width) as usize;
    let Some(key) = keys.keys().nth(column) else { return };
    let line = Stroke::new(1.0, theme::in_flight().gamma_multiply(0.8));
    p.line_segment([pos2(x(key), rect.top()), pos2(x(key), rect.bottom())], line);
    let (anchor, dx) = if at.x > rect.center().x {
        (Align2::RIGHT_BOTTOM, -10.0)
    } else {
        (Align2::LEFT_BOTTOM, 10.0)
    };
    let value = i18n::offset_under_pointer(key, of(now, key), of(before, key));
    tag(p, pos2(x(key) + dx, at.y.max(rect.top() + 20.0)), anchor, value, theme::text());
}

/// What the marks of the chart mean, when there are two kinds.
pub fn chart_legend(ui: &mut Ui, now: &str, before: &str) {
    ui.horizontal(|ui| {
        for (name, ring) in [(now, false), (before, true)] {
            let (mark, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
            if ring {
                let stroke = Stroke::new(1.5, theme::muted());
                ui.painter().circle_stroke(mark.center(), 4.0, stroke);
            } else {
                ui.painter().circle_filled(mark.center(), 4.0, theme::in_tune());
            }
            ui.label(RichText::new(name).size(theme::SMALL).color(theme::text()));
            ui.add_space(theme::GAP);
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Sound,
    Far,
    Light,
    Sheet,
    Tutorial,
}

/// Drawn, because the font has no such signs.
pub fn icon(p: &Painter, centre: Pos2, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| centre + vec2(x, y);
    let pen = Stroke::new(1.5, color);
    let line = |points: Vec<Pos2>| {
        p.add(Shape::line(points, pen));
    };
    match icon {
        Icon::Sound => {
            let body = [(-8.0, -2.5), (-5.0, -2.5), (-1.0, -6.0), (-1.0, 6.0), (-5.0, 2.5)];
            let body = body.iter().chain(&[(-8.0, 2.5)]).map(|(x, y)| at(*x, *y)).collect();
            p.add(Shape::closed_line(body, pen));
            for r in [4.0, 8.0] {
                let arc = (-4..=4).map(|i| (i as f32 * 0.2).sin_cos());
                line(arc.map(|(sin, cos)| at(cos * r, sin * r)).collect());
            }
        }
        Icon::Far => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(vec![at(x * 3.5, y * 6.5), at(x * 8.5, y * 6.5), at(x * 8.5, y * 2.5)]);
            }
        }
        Icon::Light => {
            p.circle_stroke(centre, 3.5, pen);
            for i in 0..8 {
                let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(vec![at(cos * 6.0, sin * 6.0), at(cos * 8.5, sin * 8.5)]);
            }
        }
        Icon::Sheet => {
            let page = Rect::from_center_size(centre, vec2(12.0, 15.0));
            p.rect_stroke(page, 2.0, pen, StrokeKind::Middle);
            for y in [-3.5, 0.0, 3.5] {
                line(vec![at(-3.0, y), at(3.0, y)]);
            }
        }
        Icon::Tutorial => {
            p.circle_stroke(centre, 7.5, pen);
            p.text(centre, Align2::CENTER_CENTER, "?", theme::font(theme::CAPTION), color);
        }
    }
}

pub fn is_black(key: KeyIndex) -> bool {
    matches!(key.midi() % 12, 1 | 3 | 6 | 8 | 10)
}

pub const KEYBOARD_HEIGHT: f32 = 96.0;

/// Equal columns under the waterfall, so that sound falls onto its key.
/// Returns the key that was clicked.
pub fn keyboard(
    ui: &mut Ui,
    rect: Rect,
    keys: KeyRange,
    current: Option<KeyIndex>,
    heard: Option<KeyIndex>,
    offsets: &[Option<f64>; KeyIndex::COUNT],
) -> Option<KeyIndex> {
    let width = rect.width() / keys.count() as f32;
    let first = keys.first().slot();
    let label_height = 16.0;
    let full = rect.height() - label_height;
    let response = ui.interact(rect, ui.scope_id().with("keyboard"), Sense::click());
    let p = ui.painter();
    let mut chosen = Rect::NOTHING;
    for key in keys.keys() {
        let x = rect.left() + (key.slot() - first) as f32 * width;
        let black = is_black(key);
        let height = if black { full * 0.64 } else { full };
        let r = Rect::from_min_size(pos2(x + 0.75, rect.top()), vec2(width - 1.5, height));
        p.rect_filled(r, 2.0, if black { theme::black_key() } else { theme::white_key() });
        if let Some(cents) = offsets[key.slot()] {
            let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - 16.0), r.max);
            p.rect_filled(foot, 2.0, theme::offset_shade(cents, theme::TOLERANCE_CENTS));
            // Direction without colour: a notch at the bottom for low, at the top for high.
            if cents.abs() > theme::TOLERANCE_CENTS {
                let y = if cents < 0.0 { foot.bottom() - 2.0 } else { foot.top() + 2.0 };
                let half = width * 0.22;
                let c = foot.center().x;
                p.line_segment(
                    [pos2(c - half, y), pos2(c + half, y)],
                    Stroke::new(2.0, theme::background()),
                );
            }
        }
        if Some(key) == heard {
            p.circle_filled(pos2(r.center().x, r.top() + 7.0), 4.0, theme::in_flight());
        }
        if Some(key) == current {
            chosen = r;
        }
        if key.midi() % 12 == 0 {
            p.text(
                pos2(x + width * 0.5, rect.bottom() - label_height * 0.4),
                Align2::CENTER_CENTER,
                i18n::key_name(key),
                theme::font(theme::SMALL - 1.0),
                theme::muted(),
            );
        }
    }
    // Last, so that the neighbours do not cover it.
    let ring = Stroke::new(2.0, theme::text());
    p.rect_stroke(chosen.expand(1.5), 3.0, ring, StrokeKind::Outside);
    let at = |r: &Response| {
        let slot = ((r.interact_pointer_pos()?.x - rect.left()) / width).floor();
        keys.keys().nth(slot.clamp(0.0, keys.count() as f32 - 1.0) as usize)
    };
    response.clicked().then(|| at(&response)).flatten()
}

/// Critically damped pointer with two scales.
#[derive(Clone, Debug)]
pub struct Needle {
    target: Option<f64>,
    position: f64,
    velocity: f64,
    fine: bool,
}

impl Default for Needle {
    fn default() -> Self {
        Self { target: None, position: 0.0, velocity: 0.0, fine: false }
    }
}

impl Needle {
    pub fn aim(&mut self, cents: f64) {
        if self.target.is_none() {
            // The first reading should not sweep in from zero, which would look like "in tune".
            self.position = cents;
        }
        self.target = Some(cents);
        // Hysteresis: the scale must not flicker at the border.
        self.fine = cents.abs() < if self.fine { 5.0 } else { 4.0 };
    }

    pub fn range(&self) -> f64 {
        if self.fine { 5.0 } else { 50.0 }
    }

    /// Moves by `dt` seconds. Returns whether it is still moving.
    pub fn advance(&mut self, dt: f64) -> bool {
        const STIFFNESS: f64 = 18.0;
        let Some(target) = self.target else { return false };
        // Exact step of a critically damped spring; stable for any dt.
        let x = self.position - target;
        let c = self.velocity + STIFFNESS * x;
        let decay = (-STIFFNESS * dt).exp();
        self.position = target + (x + c * dt) * decay;
        self.velocity = (self.velocity - STIFFNESS * c * dt) * decay;
        let moving = (self.position - target).abs() > 0.01 || self.velocity.abs() > 0.05;
        if !moving {
            (self.position, self.velocity) = (target, 0.0);
        }
        moving
    }
}

pub fn needle(p: &Painter, rect: Rect, needle: &Needle, tolerance: f64, opacity: f32) {
    let centre = pos2(rect.center().x, rect.bottom() - 8.0);
    let radius = (rect.height() - 34.0).min(rect.width() * 0.5);
    let range = needle.range();
    let at = |cents: f64, r: f32| -> Pos2 {
        let a = (-90.0 + (cents / range) as f32 * 62.0).to_radians();
        centre + vec2(a.cos() * r, a.sin() * r)
    };
    for i in -25..=25i32 {
        let cents = f64::from(i) / 25.0 * range;
        let big = i % 5 == 0;
        let color = if cents.abs() <= tolerance + 1e-9 {
            theme::in_tune()
        } else if big {
            theme::text()
        } else {
            theme::muted().gamma_multiply(0.5)
        };
        let (len, width) = if big { (16.0, 2.0) } else { (9.0, 1.2) };
        p.line_segment([at(cents, radius), at(cents, radius - len)], Stroke::new(width, color));
        if [-25, -10, 0, 10, 25].contains(&i) {
            p.text(
                at(cents, radius + 14.0),
                Align2::CENTER_CENTER,
                i18n::signed(cents, 0),
                theme::font(theme::SMALL),
                theme::muted(),
            );
        }
    }
    if needle.target.is_none() {
        p.circle_filled(centre, 7.0, theme::line());
        return;
    }
    let shown = needle.position.clamp(-range, range);
    let color = theme::offset_color(needle.position, tolerance).gamma_multiply(opacity);
    p.line_segment([centre, at(shown, radius - 6.0)], Stroke::new(3.0, color));
    p.circle_filled(centre, 7.0, color);
}

/// Stripes that drift right when sharp, left when flat, and stand still on target.
pub fn strobe(p: &Painter, rect: Rect, phase: f32, opacity: f32) {
    let p = p.with_clip_rect(rect);
    p.rect_filled(rect, 3.0, theme::background());
    let period = rect.width() / 8.0;
    for i in -1..=8 {
        let x = rect.left() + (i as f32 + phase.rem_euclid(1.0)) * period;
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(period * 0.5, rect.height()));
        p.rect_filled(r, 0.0, theme::muted().gamma_multiply(0.6 * opacity));
    }
}

/// Close-up of the strings with a mark on the target.
pub fn zoom(ui: &Ui, rect: Rect, picture: &mut Waterfall, strings_cents: &[f64]) {
    picture.show(ui, rect, (0.0, 1.0));
    let p = ui.painter();
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, theme::line()), StrokeKind::Outside);
    let x = |cents: f64| rect.center().x + (cents / 50.0) as f32 * rect.width() * 0.5;
    let target = Stroke::new(1.5, theme::in_tune().gamma_multiply(0.8));
    p.line_segment([pos2(x(0.0), rect.top()), pos2(x(0.0), rect.bottom())], target);
    for c in strings_cents.iter().filter(|c| c.abs() <= 50.0) {
        let tip = pos2(x(*c), rect.bottom() + 2.0);
        let color = theme::offset_color(*c, theme::TOLERANCE_CENTS);
        let mark = vec![tip, tip + vec2(-5.0, 9.0), tip + vec2(5.0, 9.0)];
        p.add(Shape::convex_polygon(mark, color, Stroke::NONE));
    }
}

/// Gives a painted instrument a text for screen readers and tests.
pub fn describe(ui: &Ui, rect: Rect, id: &str, text: &str) {
    let r = ui.interact(rect, ui.scope_id().with(id), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chart_has_a_round_scale_that_holds_everything() {
        let range = |v: &[f64]| chart_range(v.iter().copied());
        assert_eq!((range(&[]), range(&[-7.0, 3.0]), range(&[20.0])), (5.0, 10.0, 20.0));
        assert_eq!(range(&[-180.0]), 100.0);
    }

    #[test]
    fn needle_settles_without_overshoot() {
        let mut n = Needle::default();
        n.aim(-20.0);
        n.aim(3.0);
        let mut last = n.position;
        for _ in 0..200 {
            n.advance(1.0 / 60.0);
            assert!(n.position >= last - 1e-9 && n.position <= 3.0 + 1e-9);
            last = n.position;
        }
        assert!(!n.advance(1.0 / 60.0));
        assert_eq!(n.range(), 5.0);
    }
}
