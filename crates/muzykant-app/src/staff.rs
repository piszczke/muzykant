//! The sound being heard, as a ball flying along the grand staff.

use crate::{engine::ROWS_PER_S, i18n, theme};
use eframe::egui::{Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use muzykant_core::KeyIndex;
use std::collections::VecDeque;

const SPAN_S: f32 = 8.0;
const SPAN: usize = (SPAN_S * ROWS_PER_S as f32) as usize;
/// Rows the ball needs to reach a new note.
const HOP: u64 = 16;
/// A repeated key is known only from its strike; the guess of the key comes later than that.
const SETTLING: u64 = 24;

/// Diatonic steps: C4 is 35, each line or space is one more.
const MIDDLE_C: i32 = 35;
const LOWEST: i32 = 21;
const HIGHEST: i32 = 49;
const LINES: [i32; 10] = [25, 27, 29, 31, 33, 37, 39, 41, 43, 45];

/// Place on the staff and the number of octaves the note was moved down to fit there.
pub fn place(key: KeyIndex) -> (i32, i32) {
    const LETTER: [i32; 12] = [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6];
    let midi = usize::from(key.midi());
    let mut step = (midi / 12) as i32 * 7 + LETTER[midi % 12];
    let mut octaves = 0;
    while step > HIGHEST {
        step -= 7;
        octaves += 1;
    }
    while step < LOWEST {
        step += 7;
        octaves -= 1;
    }
    (step, octaves)
}

#[derive(Clone, Debug, PartialEq)]
struct Played {
    key: KeyIndex,
    from: u64,
    to: u64,
}

/// History of what was heard. Time is counted in rows, so there is no clock in it.
#[derive(Clone, Debug)]
pub struct Flight {
    tick: u64,
    notes: VecDeque<Played>,
    path: VecDeque<Option<f32>>,
    sounding: Option<KeyIndex>,
    struck: Option<u64>,
    /// Height at the start of the hop, and when it started.
    from: (f32, u64),
    ball: f32,
}

impl Default for Flight {
    fn default() -> Self {
        let rest = MIDDLE_C as f32;
        Self {
            tick: 0,
            notes: VecDeque::new(),
            path: VecDeque::new(),
            sounding: None,
            struck: None,
            from: (rest, 0),
            ball: rest,
        }
    }
}

impl Flight {
    pub fn on_strike(&mut self) {
        self.struck = Some(self.tick);
    }

    /// Last key heard, sounding or not.
    pub fn last(&self) -> Option<KeyIndex> {
        self.notes.back().map(|n| n.key)
    }

    pub fn sounding(&self) -> Option<KeyIndex> {
        self.sounding
    }

    /// One row of time.
    pub fn advance(&mut self, heard: Option<KeyIndex>) {
        self.tick += 1;
        let again = match self.struck {
            Some(at) if self.tick - at >= SETTLING => {
                self.struck = None;
                self.notes.back().is_some_and(|n| n.from < at)
            }
            _ => false,
        };
        if let Some(key) = heard
            && (heard != self.sounding || again)
        {
            self.notes.push_back(Played { key, from: self.tick, to: self.tick });
            self.from = (self.ball, self.tick);
        } else if let (Some(_), Some(last)) = (heard, self.notes.back_mut()) {
            last.to = self.tick;
        }
        self.sounding = heard;
        let hop = ((self.tick - self.from.1) as f32 / HOP as f32).min(1.0);
        if let Some(last) = self.notes.back() {
            let (start, goal) = (self.from.0, place(last.key).0 as f32);
            let smooth = hop * hop * (3.0 - 2.0 * hop);
            let lift = 3.0 + 0.12 * (goal - start).abs();
            self.ball = start + (goal - start) * smooth + lift * 4.0 * hop * (1.0 - hop);
        }
        self.path.push_back(
            (heard.is_some() || (hop < 1.0 && !self.notes.is_empty())).then_some(self.ball),
        );
        if self.path.len() > SPAN {
            self.path.pop_front();
        }
        while self.notes.front().is_some_and(|n| n.to + (SPAN as u64) < self.tick) {
            self.notes.pop_front();
        }
    }
}

struct Sheet {
    rect: Rect,
    /// Height of one diatonic step.
    unit: f32,
}

impl Sheet {
    fn new(rect: Rect) -> Self {
        Self { rect, unit: rect.height() / (HIGHEST - LOWEST + 5) as f32 }
    }

    fn y(&self, step: f32) -> f32 {
        self.rect.center().y - (step - MIDDLE_C as f32) * self.unit
    }

    fn lines(&self, p: &Painter, right: f32) {
        let stroke = Stroke::new(1.0, theme::muted().gamma_multiply(0.55));
        for step in LINES {
            let y = self.y(step as f32);
            p.line_segment([pos2(self.rect.left(), y), pos2(right, y)], stroke);
        }
        let x = self.rect.left();
        p.line_segment([pos2(x, self.y(45.0)), pos2(x, self.y(25.0))], stroke);
        self.clefs(p, x + 5.0 * self.unit);
    }

    fn clefs(&self, p: &Painter, x: f32) {
        const TREBLE: [(f32, f32); 18] = [
            (0.1, -0.9),
            (-1.0, 0.0),
            (0.0, 1.3),
            (1.6, 0.6),
            (1.7, -1.0),
            (0.2, -2.1),
            (-1.8, -1.3),
            (-2.4, 0.7),
            (-1.4, 2.7),
            (0.4, 4.4),
            (1.1, 6.2),
            (0.6, 7.8),
            (-0.3, 6.9),
            (-0.3, 4.8),
            (0.3, 1.0),
            (0.9, -3.0),
            (0.4, -4.6),
            (-0.7, -4.2),
        ];
        const BASS: [(f32, f32); 7] = [
            (-1.3, 0.1),
            (-0.9, 1.4),
            (0.3, 1.9),
            (1.5, 1.1),
            (1.6, -0.8),
            (0.5, -3.0),
            (-1.6, -4.6),
        ];
        let stroke = Stroke::new((self.unit * 0.42).max(1.4), theme::text());
        let at = |line: f32, (dx, dy): (f32, f32)| pos2(x + dx * self.unit, self.y(line + dy));
        for (line, points) in [(39.0, &TREBLE[..]), (31.0, &BASS[..])] {
            let points: Vec<Pos2> = points.iter().map(|d| at(line, *d)).collect();
            p.add(Shape::line(smooth(&points), stroke));
        }
        let dot = self.unit * 0.5;
        p.circle_filled(at(39.0, (-0.6, -4.0)), dot * 1.2, theme::text());
        p.circle_filled(at(31.0, (-1.0, 0.1)), dot * 1.3, theme::text());
        for dy in [1.0, -1.0] {
            p.circle_filled(at(31.0, (2.8, dy)), dot * 0.8, theme::text());
        }
    }

    fn head(&self, p: &Painter, x: f32, key: KeyIndex, color: Color32) {
        let (step, _) = place(key);
        let y = self.y(step as f32);
        let r = vec2(self.unit * 1.25, self.unit * 0.95);
        let ledger = Stroke::new(1.0, theme::muted());
        let extra = (LOWEST..=HIGHEST).filter(|s| {
            s % 2 != 0
                && ((*s < LINES[0] && *s >= step)
                    || (*s > LINES[9] && *s <= step)
                    || (*s == MIDDLE_C && step == MIDDLE_C))
        });
        for s in extra {
            let y = self.y(s as f32);
            p.line_segment([pos2(x - r.x * 1.7, y), pos2(x + r.x * 1.7, y)], ledger);
        }
        p.add(Shape::ellipse_filled(pos2(x, y), r, color));
        if matches!(key.midi() % 12, 1 | 3 | 6 | 8 | 10) {
            let c = pos2(x - r.x - self.unit * 1.5, y);
            let (w, h) = (self.unit * 0.45, self.unit * 1.7);
            let thin = Stroke::new(1.2, color);
            for dx in [-w, w] {
                p.line_segment([c + vec2(dx, -h), c + vec2(dx, h)], thin);
            }
            for dy in [-h * 0.35, h * 0.35] {
                let half = vec2(w * 2.2, -h * 0.14);
                p.line_segment([c + vec2(0.0, dy) - half, c + vec2(0.0, dy) + half], thin);
            }
        }
    }
}

/// Catmull–Rom curve through the points.
fn smooth(points: &[Pos2]) -> Vec<Pos2> {
    let last = points.len() - 1;
    let mut out = Vec::new();
    for i in 0..last {
        let at = |j: usize| points[j.min(last)].to_vec2();
        let (a, b, c, d) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let v = b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t
                + (b * 3.0 - a - c * 3.0 + d) * t * t * t;
            out.push((v * 0.5).to_pos2());
        }
    }
    out.extend(points.last());
    out
}

/// One note on the staff, for the cheat sheet.
pub fn note(p: &Painter, rect: Rect, key: KeyIndex) {
    let sheet = Sheet::new(rect);
    sheet.lines(p, rect.right());
    sheet.head(p, rect.center().x + sheet.unit * 3.0, key, theme::spectrum_line());
}

/// Width kept for the name of the note on the right.
const NAME: f32 = 250.0;

pub fn flight(p: &Painter, rect: Rect, f: &Flight) {
    p.rect_filled(rect, theme::RADIUS as f32, theme::panel());
    let border = Stroke::new(1.0, theme::line());
    p.rect_stroke(rect, theme::RADIUS as f32, border, StrokeKind::Inside);
    let inner = rect.shrink2(vec2(theme::CARD_PADDING, 6.0));
    let sheet = Sheet::new(inner);
    let now = inner.right() - NAME;
    let start = inner.left() + sheet.unit * 10.0;
    sheet.lines(p, now + sheet.unit * 4.0);
    let per_row = (now - start) / SPAN as f32;
    let x = |tick: u64| now - (f.tick - tick) as f32 * per_row;
    let age = |x: f32| ((x - start) / (now - start)).clamp(0.0, 1.0);

    let mut label_from = f32::MIN;
    for n in &f.notes {
        let (from, to) = (x(n.from), x(n.to).max(start));
        let color = theme::spectrum_line().gamma_multiply(0.25 + 0.65 * age(to));
        let y = sheet.y(place(n.key).0 as f32);
        let bar = Rect::from_min_max(
            pos2(from.max(start), y - sheet.unit * 0.3),
            pos2(to, y + sheet.unit * 0.3),
        );
        p.rect_filled(bar, sheet.unit * 0.3, color.gamma_multiply(0.45));
        if from < start {
            continue;
        }
        sheet.head(p, from, n.key, color);
        if from > label_from {
            let at = pos2(from, inner.bottom() + 2.0);
            let name = i18n::key_name(n.key);
            let font = theme::font(theme::SMALL);
            let drawn = p.text(at, Align2::CENTER_BOTTOM, name, font, theme::muted());
            label_from = drawn.right() + drawn.width() * 0.5 + 8.0;
        }
    }

    let first = f.tick + 1 - f.path.len() as u64;
    let points = f.path.iter().zip(first..).map(|(h, t)| h.map(|h| pos2(x(t), sheet.y(h))));
    let points: Vec<Option<Pos2>> = points.collect();
    for pair in points.windows(2) {
        if let [Some(a), Some(b)] = pair {
            let fresh = age(b.x).powi(3);
            let color = theme::mix(theme::panel(), theme::in_flight(), 0.12 + 0.8 * fresh);
            p.line_segment([*a, *b], Stroke::new(1.0 + 3.0 * fresh, color));
        }
    }
    let ball = pos2(now, sheet.y(f.ball));
    let shine = if f.sounding.is_some() { 1.0 } else { 0.3 };
    for (r, alpha) in [(4.2, 0.10), (3.0, 0.18), (2.1, 0.35)] {
        p.circle_filled(ball, sheet.unit * r, theme::in_flight().gamma_multiply(alpha * shine));
    }
    p.circle_filled(ball, sheet.unit * 1.5, theme::in_flight().gamma_multiply(0.4 + 0.6 * shine));
    p.circle_filled(
        ball - vec2(0.5, 0.5) * sheet.unit,
        sheet.unit * 0.45,
        theme::text().gamma_multiply(shine),
    );

    let left = now + sheet.unit * 6.0;
    let middle = inner.center().y;
    let write = |y: f32, s: &str, size: f32, color: Color32| {
        p.text(pos2(left, y), Align2::LEFT_CENTER, s, theme::font(size), color);
    };
    write(middle - 42.0, i18n::HEARD, theme::SMALL, theme::muted());
    if let Some(key) = f.sounding {
        write(middle - 8.0, &i18n::key_name(key), theme::VERB, theme::text());
        write(middle + 30.0, &i18n::heard_key(key), theme::SMALL, theme::muted());
        let shift = i18n::octave_shift(place(key).1);
        write(middle + 48.0, shift, theme::SMALL, theme::muted());
    } else {
        write(middle - 8.0, i18n::HEARD_NOTHING, theme::VALUE, theme::muted());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: u8) -> KeyIndex {
        KeyIndex::new(k).unwrap()
    }

    fn run(f: &mut Flight, heard: Option<KeyIndex>, rows: usize) {
        for _ in 0..rows {
            f.advance(heard);
        }
    }

    #[test]
    fn notes_sit_on_the_right_lines() {
        // C4, A4 in the second space, G2 on the lowest line of the bass, B4 with no sharp.
        assert_eq!([40, 49, 23, 51].map(|k| place(key(k))), [(35, 0), (40, 0), (25, 0), (41, 0)]);
        assert_eq!(place(KeyIndex::FIRST), (26, -2));
        assert_eq!(place(KeyIndex::LAST), (49, 2));
        assert!(KeyIndex::all().all(|k| (LOWEST..=HIGHEST).contains(&place(k).0)));
    }

    #[test]
    fn ball_rises_and_lands_on_the_note() {
        let mut f = Flight::default();
        run(&mut f, Some(key(49)), 8);
        assert!(f.ball > 38.0, "on its way, above the straight line: {}", f.ball);
        run(&mut f, Some(key(49)), 20);
        assert_eq!(f.ball, 40.0);
    }

    #[test]
    fn repeated_strike_is_a_new_note_and_a_late_guess_is_not() {
        let mut f = Flight::default();
        f.on_strike();
        run(&mut f, None, 10);
        run(&mut f, Some(key(49)), 60);
        assert_eq!(f.notes.len(), 1);
        f.on_strike();
        run(&mut f, Some(key(49)), 60);
        assert_eq!(f.notes.len(), 2);
    }

    #[test]
    fn old_notes_are_forgotten() {
        let mut f = Flight::default();
        run(&mut f, Some(key(49)), 5);
        run(&mut f, None, 2 * SPAN);
        assert!(f.notes.is_empty() && f.path.len() == SPAN);
        assert_eq!(f.sounding(), None);
    }
}
