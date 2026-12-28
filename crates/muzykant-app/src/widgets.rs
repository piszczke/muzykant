//! Instruments drawn with the painter. They take plain values and compute no measurements.

use crate::{i18n, theme};
use eframe::egui::{
    Align2, Color32, ColorImage, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, WidgetInfo, pos2, vec2,
};
use muzykant_core::KeyIndex;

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

    /// Newest row at the top, falling down.
    pub fn show(&mut self, ui: &Ui, rect: Rect) {
        let blank = || ColorImage::filled([self.columns, self.rows], theme::BACKGROUND);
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
        let uv = |top: f32, bottom: f32| Rect::from_min_max(pos2(0.0, top), pos2(1.0, bottom));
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
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, theme::LINE));
    let step = rect.width() / levels.len() as f32;
    let at = |i: usize, v: f32| {
        pos2(rect.left() + (i as f32 + 0.5) * step, rect.bottom() - v * rect.height())
    };
    for (i, v) in levels.iter().enumerate().filter(|(_, v)| **v > 0.02) {
        let color = theme::heat(0.25 + v * 0.6).gamma_multiply(0.55);
        p.line_segment([at(i, 0.0), at(i, *v)], Stroke::new(step.max(1.0), color));
    }
    let line = levels.iter().enumerate().map(|(i, v)| at(i, *v)).collect();
    p.add(Shape::line(line, Stroke::new(1.5, theme::SPECTRUM_LINE)));
}

pub fn is_black(key: KeyIndex) -> bool {
    matches!(key.midi() % 12, 1 | 3 | 6 | 8 | 10)
}

pub const KEYBOARD_HEIGHT: f32 = 96.0;

/// 88 equal columns under the waterfall, so that sound falls onto its key.
/// Returns the key that was clicked.
pub fn keyboard(
    ui: &mut Ui,
    rect: Rect,
    current: Option<KeyIndex>,
    offsets: &[Option<f64>; KeyIndex::COUNT],
) -> Option<KeyIndex> {
    let width = rect.width() / KeyIndex::COUNT as f32;
    let label_height = 16.0;
    let full = rect.height() - label_height;
    let response = ui.interact(rect, ui.scope_id().with("keyboard"), Sense::click());
    let p = ui.painter();
    let mut chosen = Rect::NOTHING;
    for key in KeyIndex::all() {
        let x = rect.left() + key.slot() as f32 * width;
        let black = is_black(key);
        let height = if black { full * 0.64 } else { full };
        let r = Rect::from_min_size(pos2(x + 0.75, rect.top()), vec2(width - 1.5, height));
        p.rect_filled(r, 2.0, if black { theme::BLACK_KEY } else { theme::WHITE_KEY });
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
                    Stroke::new(2.0, theme::BACKGROUND),
                );
            }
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
                theme::MUTED,
            );
        }
    }
    // Last, so that the neighbours do not cover it.
    let ring = Stroke::new(2.0, theme::TEXT);
    p.rect_stroke(chosen.expand(1.5), 3.0, ring, StrokeKind::Outside);
    let at = |r: &Response| {
        let slot = ((r.interact_pointer_pos()?.x - rect.left()) / width).floor();
        KeyIndex::new((slot.clamp(0.0, 87.0)) as u8 + 1)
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
            theme::IN_TUNE
        } else if big {
            theme::TEXT
        } else {
            theme::MUTED.gamma_multiply(0.5)
        };
        let (len, width) = if big { (16.0, 2.0) } else { (9.0, 1.2) };
        p.line_segment([at(cents, radius), at(cents, radius - len)], Stroke::new(width, color));
        if [-25, -10, 0, 10, 25].contains(&i) {
            p.text(
                at(cents, radius + 14.0),
                Align2::CENTER_CENTER,
                i18n::signed(cents, 0),
                theme::font(theme::SMALL),
                theme::MUTED,
            );
        }
    }
    if needle.target.is_none() {
        p.circle_filled(centre, 7.0, theme::LINE);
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
    p.rect_filled(rect, 3.0, theme::BACKGROUND);
    let period = rect.width() / 8.0;
    for i in -1..=8 {
        let x = rect.left() + (i as f32 + phase.rem_euclid(1.0)) * period;
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(period * 0.5, rect.height()));
        p.rect_filled(r, 0.0, theme::MUTED.gamma_multiply(0.6 * opacity));
    }
}

/// Close-up of the strings with a mark on the target.
pub fn zoom(ui: &Ui, rect: Rect, picture: &mut Waterfall, strings_cents: &[f64]) {
    picture.show(ui, rect);
    let p = ui.painter();
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, theme::LINE), StrokeKind::Outside);
    let x = |cents: f64| rect.center().x + (cents / 50.0) as f32 * rect.width() * 0.5;
    let target = Stroke::new(1.5, theme::IN_TUNE.gamma_multiply(0.8));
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
