//! Every colour and distance of the UI.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, Visuals};

pub const BACKGROUND: Color32 = Color32::from_rgb(9, 11, 17);
pub const PANEL: Color32 = Color32::from_rgb(17, 21, 31);
pub const LINE: Color32 = Color32::from_rgb(36, 43, 59);
pub const TEXT: Color32 = Color32::from_rgb(232, 236, 245);
pub const MUTED: Color32 = Color32::from_rgb(139, 149, 170);
pub const LOW: Color32 = Color32::from_rgb(77, 163, 255);
pub const HIGH: Color32 = Color32::from_rgb(255, 138, 76);
pub const IN_TUNE: Color32 = Color32::from_rgb(45, 212, 167);
pub const STOP: Color32 = Color32::from_rgb(255, 92, 92);
pub const WHITE_KEY: Color32 = Color32::from_rgb(46, 53, 70);
pub const BLACK_KEY: Color32 = Color32::from_rgb(24, 28, 39);
pub const SPECTRUM_LINE: Color32 = Color32::from_rgb(255, 214, 170);

/// The ball on the staff and the frame of the tutorial: no meaning of low or high.
pub const IN_FLIGHT: Color32 = Color32::from_rgb(196, 148, 255);
/// Over everything the tutorial is not talking about.
pub const SHADE: Color32 = Color32::from_rgba_premultiplied(4, 5, 8, 190);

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

pub fn apply(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = BACKGROUND;
    v.window_fill = PANEL;
    v.extreme_bg_color = BACKGROUND;
    v.text_edit_bg_color = Some(WHITE_KEY);
    v.window_stroke = Stroke::new(1.0, LINE);
    v.selection.bg_fill = LOW.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = LOW;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(6);
        w.fg_stroke.color = TEXT;
    }
    v.widgets.inactive.weak_bg_fill = WHITE_KEY;
    v.widgets.inactive.bg_fill = WHITE_KEY;
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.set_theme(egui::Theme::Dark);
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

/// Perceptually even dark-to-light scale in the manner of magma.
pub fn heat(level: f32) -> Color32 {
    const STOPS: [(f32, Color32); 7] = [
        (0.0, BACKGROUND),
        (0.18, Color32::from_rgb(27, 16, 68)),
        (0.38, Color32::from_rgb(81, 18, 124)),
        (0.56, Color32::from_rgb(183, 55, 121)),
        (0.74, Color32::from_rgb(251, 135, 97)),
        (0.9, Color32::from_rgb(254, 213, 135)),
        (1.0, Color32::from_rgb(252, 253, 230)),
    ];
    let v = level.clamp(0.0, 1.0);
    let i = STOPS.iter().skip(1).position(|s| v <= s.0).unwrap_or(STOPS.len() - 2);
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    mix(a.1, b.1, (v - a.0) / (b.0 - a.0))
}

/// Blue below, orange above, green in tolerance. Never the only carrier of meaning.
pub fn offset_color(cents: f64, tolerance: f64) -> Color32 {
    if cents.abs() <= tolerance {
        IN_TUNE
    } else if cents < 0.0 {
        LOW
    } else {
        HIGH
    }
}

/// Same hues, paler for small errors: for the key map.
pub fn offset_shade(cents: f64, tolerance: f64) -> Color32 {
    let full = offset_color(cents, tolerance);
    if cents.abs() <= tolerance {
        return full;
    }
    mix(mix(PANEL, full, 0.4), full, (cents.abs() / 25.0) as f32)
}
