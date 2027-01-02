//! Every colour and distance of the UI.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, Visuals};
use std::cell::Cell;

/// The same meanings in every theme; only the shades differ.
struct Palette {
    background: Color32,
    panel: Color32,
    line: Color32,
    text: Color32,
    muted: Color32,
    low: Color32,
    high: Color32,
    in_tune: Color32,
    stop: Color32,
    /// Also buttons and text fields.
    white_key: Color32,
    black_key: Color32,
    spectrum_line: Color32,
    /// The ball on the staff and the frame of the tutorial: no meaning of low or high.
    in_flight: Color32,
    /// Over everything the tutorial is not talking about.
    shade: Color32,
    /// From silence to the loudest sound, in perceptually even steps in the manner of magma.
    heat: [(f32, Color32); 7],
}

static DARK: Palette = Palette {
    background: Color32::from_rgb(9, 11, 17),
    panel: Color32::from_rgb(17, 21, 31),
    line: Color32::from_rgb(36, 43, 59),
    text: Color32::from_rgb(232, 236, 245),
    muted: Color32::from_rgb(139, 149, 170),
    low: Color32::from_rgb(77, 163, 255),
    high: Color32::from_rgb(255, 138, 76),
    in_tune: Color32::from_rgb(45, 212, 167),
    stop: Color32::from_rgb(255, 92, 92),
    white_key: Color32::from_rgb(46, 53, 70),
    black_key: Color32::from_rgb(24, 28, 39),
    spectrum_line: Color32::from_rgb(255, 214, 170),
    in_flight: Color32::from_rgb(196, 148, 255),
    shade: Color32::from_rgba_premultiplied(4, 5, 8, 190),
    heat: [
        (0.0, Color32::from_rgb(9, 11, 17)),
        (0.18, Color32::from_rgb(27, 16, 68)),
        (0.38, Color32::from_rgb(81, 18, 124)),
        (0.56, Color32::from_rgb(183, 55, 121)),
        (0.74, Color32::from_rgb(251, 135, 97)),
        (0.9, Color32::from_rgb(254, 213, 135)),
        (1.0, Color32::from_rgb(252, 253, 230)),
    ],
};

/// For a room in full daylight, where a dark screen turns into a mirror.
static LIGHT: Palette = Palette {
    background: Color32::from_rgb(236, 239, 245),
    panel: Color32::from_rgb(250, 251, 254),
    line: Color32::from_rgb(200, 206, 219),
    text: Color32::from_rgb(24, 28, 40),
    muted: Color32::from_rgb(82, 91, 112),
    low: Color32::from_rgb(12, 92, 184),
    high: Color32::from_rgb(172, 68, 10),
    in_tune: Color32::from_rgb(8, 112, 84),
    stop: Color32::from_rgb(190, 28, 38),
    white_key: Color32::from_rgb(208, 214, 227),
    black_key: Color32::from_rgb(150, 158, 178),
    spectrum_line: Color32::from_rgb(120, 40, 90),
    in_flight: Color32::from_rgb(118, 66, 196),
    shade: Color32::from_rgba_premultiplied(8, 10, 16, 140),
    heat: [
        (0.0, Color32::from_rgb(236, 239, 245)),
        (0.18, Color32::from_rgb(250, 222, 190)),
        (0.38, Color32::from_rgb(252, 170, 125)),
        (0.56, Color32::from_rgb(222, 90, 106)),
        (0.74, Color32::from_rgb(150, 40, 128)),
        (0.9, Color32::from_rgb(80, 18, 123)),
        (1.0, Color32::from_rgb(25, 12, 60)),
    ],
};

thread_local! {
    /// Everything is painted by one thread, and every test has its own.
    static CHOSEN: Cell<&'static Palette> = const { Cell::new(&DARK) };
}

fn is_light() -> bool {
    std::ptr::eq(CHOSEN.get(), &LIGHT)
}

pub fn background() -> Color32 {
    CHOSEN.get().background
}

pub fn panel() -> Color32 {
    CHOSEN.get().panel
}

pub fn line() -> Color32 {
    CHOSEN.get().line
}

pub fn text() -> Color32 {
    CHOSEN.get().text
}

pub fn muted() -> Color32 {
    CHOSEN.get().muted
}

pub fn low() -> Color32 {
    CHOSEN.get().low
}

pub fn high() -> Color32 {
    CHOSEN.get().high
}

pub fn in_tune() -> Color32 {
    CHOSEN.get().in_tune
}

pub fn stop() -> Color32 {
    CHOSEN.get().stop
}

pub fn white_key() -> Color32 {
    CHOSEN.get().white_key
}

pub fn black_key() -> Color32 {
    CHOSEN.get().black_key
}

pub fn spectrum_line() -> Color32 {
    CHOSEN.get().spectrum_line
}

pub fn in_flight() -> Color32 {
    CHOSEN.get().in_flight
}

pub fn shade() -> Color32 {
    CHOSEN.get().shade
}

pub const MARGIN: f32 = 20.0;
pub const GAP: f32 = 14.0;
pub const RADIUS: u8 = 10;
pub const CARD_PADDING: f32 = 18.0;

pub const TITLE: f32 = 24.0;
/// The one line that must be readable from 1.5 m, hands on the lever.
pub const VERB: f32 = 44.0;
/// Order on the tuning card.
pub const ORDER: f32 = 60.0;
/// The same order seen from the piano, two metres away.
pub const FAR_ORDER: f32 = 150.0;
/// Card height at which the far view has its full size.
pub const FAR_HEIGHT: f32 = 430.0;
pub const VALUE: f32 = 26.0;
pub const BODY: f32 = 16.0;
pub const SMALL: f32 = 13.0;
/// Under an icon.
pub const CAPTION: f32 = 12.0;

/// Within this many cents a key counts as in tune.
pub const TOLERANCE_CENTS: f64 = 2.0;

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Width of text blocks and forms, for comfortable reading.
pub const COLUMN: f32 = 640.0;

/// Changes the theme if it is not the one in use. Returns whether it did.
pub fn follow(ctx: &egui::Context, light: bool) -> bool {
    let changes = light != is_light();
    if changes {
        CHOSEN.set(if light { &LIGHT } else { &DARK });
        apply(ctx);
    }
    changes
}

pub fn apply(ctx: &egui::Context) {
    let theme = if is_light() { egui::Theme::Light } else { egui::Theme::Dark };
    let mut v = if is_light() { Visuals::light() } else { Visuals::dark() };
    v.panel_fill = background();
    v.window_fill = panel();
    v.extreme_bg_color = background();
    v.text_edit_bg_color = Some(white_key());
    v.window_stroke = Stroke::new(1.0, line());
    v.selection.bg_fill = low().gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, text());
    v.hyperlink_color = low();
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
        w.fg_stroke.color = text();
    }
    v.widgets.inactive.weak_bg_fill = white_key();
    v.widgets.inactive.bg_fill = white_key();
    ctx.set_visuals_of(theme, v);
    ctx.set_theme(theme);
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = egui::vec2(12.0, 7.0);
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        for (style, font) in &mut s.text_styles {
            font.size = if *style == egui::TextStyle::Small { SMALL } else { BODY };
        }
    });
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn heat(level: f32) -> Color32 {
    let stops = &CHOSEN.get().heat;
    let v = level.clamp(0.0, 1.0);
    let i = stops.iter().skip(1).position(|s| v <= s.0).unwrap_or(stops.len() - 2);
    let (a, b) = (stops[i], stops[i + 1]);
    mix(a.1, b.1, (v - a.0) / (b.0 - a.0))
}

/// Blue below, orange above, green in tolerance. Never the only carrier of meaning.
pub fn offset_color(cents: f64, tolerance: f64) -> Color32 {
    if cents.abs() <= tolerance {
        in_tune()
    } else if cents < 0.0 {
        low()
    } else {
        high()
    }
}

/// Same hues, paler for small errors: for the key map.
pub fn offset_shade(cents: f64, tolerance: f64) -> Color32 {
    let full = offset_color(cents, tolerance);
    if cents.abs() <= tolerance {
        return full;
    }
    mix(mix(panel(), full, 0.4), full, (cents.abs() / 25.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG 2.2: 4.5 is the least for text.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        light(a).max(light(b)) / light(a).min(light(b))
    }

    #[test]
    fn every_text_is_readable_in_every_theme() {
        for p in [&DARK, &LIGHT] {
            for (i, c) in [p.text, p.muted, p.low, p.high, p.in_tune, p.stop].iter().enumerate() {
                for ground in [p.background, p.panel] {
                    let got = contrast(*c, ground);
                    assert!(got >= 4.5, "colour {i} on {ground:?}: {got}");
                }
            }
            assert!(contrast(p.text, p.white_key) >= 4.5);
        }
    }

    #[test]
    fn louder_always_stands_out_more() {
        for p in [&DARK, &LIGHT] {
            CHOSEN.set(p);
            let steps: Vec<f32> =
                (0..=20).map(|i| contrast(heat(i as f32 / 20.0), p.background)).collect();
            assert!(steps.windows(2).all(|w| w[1] > w[0]), "{steps:?}");
        }
    }
}
