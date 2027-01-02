//! Layout of the meter screen.

use crate::{
    help::{self, Places},
    i18n,
    input::Source,
    microphone, pad, screens, staff,
    state::{Intent, Screen, State},
    theme,
    update::Update,
    widgets::{self, Icon},
};
use eframe::egui::{
    self, Align, Align2, Color32, ComboBox, CornerRadius, DragValue, Layout, PopupCloseBehavior,
    Rect, RichText, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use muzykant_core::{
    KeyIndex, KeyRange,
    diagnosis::{SPREAD_TOLERANCE_CENTS, Spread},
};

const HEADER: f32 = 56.0;
const SPECTRUM: f32 = 130.0;

pub fn show(ui: &mut Ui, state: &mut State) -> Vec<Intent> {
    let mut intents = Vec::new();
    if theme::follow(ui.ctx(), state.settings.light) {
        // Painted in the old colours.
        state.waterfall.clear();
        state.zoom.clear();
        ui.ctx().request_repaint();
    }
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::background());
    pad::act(ui, state, &mut intents);
    let area = full.shrink2(vec2(theme::MARGIN, 0.0));
    let header = Rect::from_min_size(area.min, vec2(area.width(), HEADER));
    child(ui, header, |ui| top_bar(ui, state, &mut intents));
    progress(ui, header, state);
    let below = Rect::from_min_max(header.left_bottom(), area.max);
    match state.screen {
        Screen::Meter | Screen::Guide | Screen::Tune => {}
        Screen::Profile => {
            child(ui, below, |ui| screens::profile(ui, state, &mut intents));
            return intents;
        }
        Screen::Summary => {
            child(ui, below, |ui| screens::summary(ui, state, &mut intents));
            return intents;
        }
        Screen::Checklist => {
            child(ui, below, |ui| screens::checklist(ui, state, &mut intents));
            return intents;
        }
        Screen::Outcome => {
            child(ui, below, |ui| screens::outcome(ui, state, &mut intents));
            return intents;
        }
        Screen::Microphone => {
            child(ui, below, |ui| microphone::show(ui, state, &mut intents));
            return intents;
        }
    }

    let tuning = state.screen == Screen::Tune;
    if tuning && state.settings.far && state.tutorial.is_none() && !state.sheet {
        far(ui, below, state, &mut intents);
        keys_pressed(ui, state, &mut intents);
        return intents;
    }
    let cards_height = if tuning {
        (full.height() * 0.36).clamp(280.0, 380.0)
    } else {
        (full.height() * 0.24).clamp(200.0, 300.0)
    };
    // While tuning, the order has to be large, so the staff gives up its place there too.
    let explained = state.tutorial == Some(help::STAFF_STEP);
    let with_staff = !tuning && (!state.settings.staff_hidden || explained);
    let staff_height = if with_staff { (full.height() * 0.17).clamp(110.0, 170.0) } else { 0.0 };
    let bottom = full.bottom() - theme::MARGIN * 0.8;
    let staff =
        Rect::from_min_max(pos2(area.left(), bottom - staff_height), pos2(area.right(), bottom));
    let cards_bottom = if with_staff { staff.top() - theme::GAP * 0.6 } else { bottom };
    let cards = Rect::from_min_max(
        pos2(area.left(), cards_bottom - cards_height),
        pos2(area.right(), cards_bottom),
    );
    let keys = Rect::from_min_max(
        pos2(area.left(), cards.top() - widgets::KEYBOARD_HEIGHT - theme::GAP * 0.6),
        pos2(area.right(), cards.top() - theme::GAP * 0.6),
    );
    let sound = Rect::from_min_max(header.left_bottom(), pos2(area.right(), keys.top() - 6.0));
    let (spectrum, waterfall) = picture(ui, sound, state);
    if let Some(key) = widgets::keyboard(
        ui,
        keys,
        state.map.keys,
        Some(state.key),
        state.flight.sounding(),
        &state.offsets,
    ) {
        intents.push(Intent::SelectKey(key));
    }
    let [a, b, c] = columns(cards, if tuning { [0.46, 0.31, 0.23] } else { [0.33, 0.38, 0.29] });
    card(ui, a, |ui| {
        if tuning {
            screens::action(ui, state, &mut intents);
        } else {
            verdict(ui, state);
        }
        corner(ui, state, &mut intents);
    });
    card(ui, b, |ui| meter(ui, state));
    card(ui, c, |ui| chorus(ui, state));
    if with_staff {
        staff::flight(ui.painter(), staff, &state.flight);
        let heard = state.flight.sounding().map_or(i18n::HEARD_NOTHING.into(), i18n::key_name);
        widgets::describe(ui, staff, "staff", &format!("{}: {heard}", i18n::HEARD));
    }
    keys_pressed(ui, state, &mut intents);
    if state.sheet {
        help::sheet(
            ui,
            Rect::from_min_max(header.left_bottom(), pos2(area.right(), bottom)),
            state,
        );
    }
    let places = Places {
        header,
        spectrum,
        waterfall,
        keyboard: keys,
        verdict: a,
        meter: b,
        chorus: c,
        staff: if with_staff { staff } else { a },
    };
    help::tutorial(ui, full, &places, state, &mut intents);
    intents
}

/// A thin line under the bar, as long as the part that is behind.
fn progress(ui: &Ui, header: Rect, state: &State) {
    let (left, all) = match (state.screen, &state.session, &state.work) {
        (Screen::Guide, Some(s), _) => (s.left(), s.range().count()),
        (Screen::Tune, _, Some(w)) => (w.left(), w.total()),
        _ => return,
    };
    let part = 1.0 - left as f32 / all.max(1) as f32;
    let top = header.bottom() - 3.0;
    let line = Rect::from_min_max(pos2(header.left(), top), header.max);
    let p = ui.painter();
    p.rect_filled(line, 1.5, theme::line());
    let behind = Rect::from_min_size(line.min, vec2(line.width() * part, line.height()));
    p.rect_filled(behind, 1.5, theme::in_flight());
    widgets::describe(ui, line, "progress", &i18n::percent(part));
}

/// For someone who stands at the pins: the order on the whole screen, and the needle.
fn far(ui: &mut Ui, area: Rect, state: &State, intents: &mut Vec<Intent>) {
    let area = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - theme::GAP));
    let split = area.top() + area.height() * 0.58;
    let order = Rect::from_min_max(area.min, pos2(area.right(), split - theme::GAP));
    card(ui, order, |ui| {
        screens::action_far(ui, state, intents);
        corner(ui, state, intents);
    });
    let below = Rect::from_min_max(pos2(area.left(), split), area.max);
    card(ui, below, |ui| meter(ui, state));
    notice(ui, below, state);
}

/// A long name is cut, because it must not push everything else aside.
fn fixed_width<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let spacing = ui.spacing();
    let size = vec2(width, spacing.interact_size.y + 2.0 * spacing.button_padding.y);
    let layout = Layout::left_to_right(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_max_width(width);
        add(ui)
    })
    .inner
}

/// Common sizes and any other range.
pub(crate) fn keyboard_picker(
    ui: &mut Ui,
    id: &str,
    width: f32,
    keys: &mut KeyRange,
) -> egui::Response {
    ComboBox::from_id_salt(id)
        .selected_text(i18n::keyboard(*keys))
        .width(width)
        .truncate()
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            for common in KeyRange::COMMON {
                if ui.selectable_label(*keys == common, i18n::keyboard(common)).clicked() {
                    *keys = common;
                    ui.close();
                }
            }
            ui.separator();
            ui.label(text(i18n::KEYBOARD_CUSTOM, theme::BODY, theme::muted()));
            let (mut first, mut last) = (keys.first().get(), keys.last().get());
            for (value, what) in
                [(&mut first, i18n::KEYBOARD_FIRST), (&mut last, i18n::KEYBOARD_LAST)]
            {
                ui.horizontal(|ui| {
                    let range = 1..=KeyIndex::LAST.get();
                    let field = ui.add(DragValue::new(value).range(range).speed(0.1));
                    let name = i18n::from_key(what, *value);
                    let label = ui.label(text(name, theme::BODY, theme::text()));
                    field.labelled_by(label.id);
                });
            }
            // Half-typed ranges that make no sense are not taken.
            let ends = KeyIndex::new(first).zip(KeyIndex::new(last));
            if let Some(range) = ends.and_then(|(a, b)| KeyRange::new(a, b)) {
                *keys = range;
            }
        })
        .response
}

pub(crate) fn child<R>(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope_builder(UiBuilder::new().max_rect(rect), add).inner
}

fn columns<const N: usize>(rect: Rect, shares: [f32; N]) -> [Rect; N] {
    let usable = rect.width() - theme::GAP * (N as f32 - 1.0);
    let mut x = rect.left();
    shares.map(|s| {
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(usable * s, rect.height()));
        x = r.right() + theme::GAP;
        r
    })
}

pub(crate) fn card(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    let radius = CornerRadius::same(theme::RADIUS);
    ui.painter().rect_filled(rect, radius, theme::panel());
    let border = Stroke::new(1.0, theme::line());
    ui.painter().rect_stroke(rect, radius, border, StrokeKind::Inside);
    child(ui, rect.shrink(theme::CARD_PADDING), add);
}

pub(crate) fn text(s: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(s).size(size).color(color)
}

/// Below this width the bar keeps only what cannot be guessed.
const WIDE_BAR: f32 = 1200.0;

fn top_bar(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    let wide = ui.max_rect().width() >= WIDE_BAR;
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let playing = matches!(state.screen, Screen::Meter | Screen::Guide | Screen::Tune);
        if wide || !playing {
            let name = ui.label(text(i18n::APP, theme::TITLE, theme::text()));
            if let Update::Newer(v) = &state.update {
                // A dot that asks for nothing; the details are next to the diagnosis.
                let at = name.rect.right_top() + vec2(4.0, 6.0);
                ui.painter().circle_filled(at, 4.0, theme::in_flight());
                name.on_hover_text(i18n::update_newer(&v.to_string()));
            }
            ui.add_space(theme::GAP);
        }
        if !playing {
            if ui.button(i18n::BACK).clicked() {
                intents.push(Intent::Show(Screen::Meter));
            }
            return;
        }
        let step = |by: i16| state.neighbour(by);
        for (sign, hint, by) in [("−", i18n::PREVIOUS_KEY, -1), ("+", i18n::NEXT_KEY, 1)] {
            let button = ui.add_enabled(step(by).is_some(), egui::Button::new(sign));
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, step(by).is_some(), hint)
            });
            if button.on_hover_text(hint).clicked() {
                intents.extend(step(by).map(Intent::SelectKey));
            }
        }
        ui.add_space(theme::GAP);
        if let (Screen::Guide, Some(session)) = (state.screen, &state.session) {
            screens::guide_bar(ui, state, session, wide, intents);
        } else if let (Screen::Tune, Some(work)) = (state.screen, &state.work) {
            screens::tuning_bar(ui, state, work, wide, intents);
        } else if ui.button(i18n::DIAGNOSIS).clicked() {
            intents.push(Intent::Show(Screen::Profile));
        }
        let strings = state.map.strings(state.key);
        if strings > 1 && state.screen == Screen::Meter {
            ui.add_space(theme::GAP);
            if wide {
                ui.label(text(i18n::SOUNDING, theme::BODY, theme::muted()));
            }
            for n in 1..=strings {
                let button = ui.selectable_label(state.sounding == n, n.to_string());
                if button.on_hover_text(i18n::SOUNDING).clicked() {
                    intents.push(Intent::SetSounding(n));
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right_side(ui, state, wide, intents);
        });
    });
}

fn right_side(ui: &mut Ui, state: &mut State, wide: bool, intents: &mut Vec<Intent>) {
    let width = if wide { 190.0 } else { 115.0 };
    let picker = fixed_width(ui, width, |ui| source_picker(ui, state, width, intents));
    if wide {
        let label = ui.label(text(i18n::INPUT, theme::BODY, theme::muted()));
        picker.clone().labelled_by(label.id);
    }
    picker.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, i18n::INPUT);
        info.current_text_value = Some(state.source.label());
        info
    });
    picker.on_hover_text(i18n::INPUT);
    if state.screen == Screen::Meter {
        let mut keys = state.map.keys;
        let picker = fixed_width(ui, width, |ui| keyboard_picker(ui, "keyboard", width, &mut keys));
        picker.on_hover_text(i18n::KEYBOARD);
        if keys != state.map.keys {
            intents.push(Intent::SetKeyboard(keys));
        }
    }
    if icon_button(ui, Icon::Tutorial, i18n::TUTORIAL, "I", None) {
        state.tutorial = Some(0);
    }
    if icon_button(ui, Icon::Sheet, i18n::SHEET, "S", Some(state.sheet)) {
        state.sheet = !state.sheet;
    }
    if state.screen == Screen::Meter
        && icon_button(ui, Icon::Light, i18n::LIGHT, "M", Some(state.settings.light))
    {
        toggle_light(state, intents);
    }
    if state.screen == Screen::Tune {
        if icon_button(ui, Icon::Far, i18n::FAR, "W", Some(state.settings.far)) {
            toggle_far(state, intents);
        }
        if icon_button(ui, Icon::Sound, i18n::SOUNDS, "D", Some(state.settings.sounds)) {
            toggle_sounds(state, intents);
        }
    }
    if let Some(ms) = state.frame_p95_ms {
        ui.label(text(i18n::frame_time(ms), theme::SMALL, theme::muted()));
    }
    if state.dropouts > 0 {
        ui.label(text(i18n::dropouts(state.dropouts), theme::SMALL, theme::high()));
    }
}

/// A picture with its name below. `on` is `None` for a button that only starts something.
fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    (name, full): (&str, &str),
    key: &str,
    on: Option<bool>,
) -> bool {
    let font = theme::font(theme::CAPTION);
    let width = ui.painter().layout_no_wrap(name.into(), font.clone(), theme::text()).size().x;
    let (rect, button) =
        ui.allocate_exact_size(vec2(width.max(36.0) + 12.0, 44.0), egui::Sense::click());
    let on_now = on == Some(true);
    button.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, full),
        None => egui::WidgetInfo::labeled(egui::Role::Button, true, full),
    });
    let visuals = ui.style().interact_selectable(&button, on_now);
    let p = ui.painter();
    if on_now || button.hovered() || button.has_focus() {
        p.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    }
    if button.has_focus() {
        p.rect_stroke(rect, visuals.corner_radius, visuals.bg_stroke, StrokeKind::Inside);
    }
    let color = if on_now || button.hovered() { theme::text() } else { theme::muted() };
    widgets::icon(p, pos2(rect.center().x, rect.top() + 15.0), icon, color);
    let at = pos2(rect.center().x, rect.bottom() - 4.0);
    p.text(at, Align2::CENTER_BOTTOM, name, font, color);
    button.on_hover_text(format!("{full} ({key})")).clicked()
}

pub(crate) fn source_picker(
    ui: &mut Ui,
    state: &State,
    width: f32,
    intents: &mut Vec<Intent>,
) -> egui::Response {
    ComboBox::from_id_salt("source")
        .selected_text(state.source.label())
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            let mut offer = vec![Source::Synth, Source::DefaultMicrophone];
            offer.extend(state.microphones.iter().cloned().map(Source::Microphone));
            if !offer.contains(&state.source) {
                offer.push(state.source.clone());
            }
            for source in offer {
                if ui.selectable_label(state.source == source, source.label()).clicked() {
                    intents.push(Intent::SelectSource(source));
                }
            }
        })
        .response
}

/// Returns where the spectrum and the waterfall are.
fn picture(ui: &mut Ui, rect: Rect, state: &mut State) -> (Rect, Rect) {
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), SPECTRUM.min(rect.height() * 0.36)));
    let fall = Rect::from_min_max(pos2(rect.left(), top.bottom() + 3.0), rect.max);
    let axis = widgets::Axis { rect, keys: state.map.keys, a4_hz: state.curve.a4_hz };
    widgets::spectrum(ui.painter(), top, &state.spectrum[axis.columns()]);
    widgets::db_scale(ui.painter(), top, state.top_db);
    state.waterfall.show(ui, fall, axis.across());
    if state.grid {
        widgets::frequency_grid(ui.painter(), &axis, fall);
    }
    widgets::pointer_readout(ui, &axis, rect, &state.spectrum, state.top_db);
    notice(ui, fall, state);
    (top, fall)
}

/// A problem, in the middle of this place.
fn notice(ui: &Ui, over: Rect, state: &State) {
    if let Some(notice) = &state.notice {
        let p = ui.painter();
        let galley = p.layout(
            notice.clone(),
            theme::font(theme::BODY + 2.0),
            theme::text(),
            over.width() * 0.6,
        );
        let at = Align2::CENTER_CENTER.anchor_size(over.center(), galley.size());
        p.rect_filled(at.expand(theme::CARD_PADDING), theme::RADIUS as f32, theme::panel());
        p.galley(at.min, galley, theme::text());
        widgets::describe(ui, at, "notice", notice);
    }
}

fn verdict(ui: &mut Ui, state: &State) {
    if state.screen == Screen::Guide
        && state.session.as_ref().is_some_and(|s| s.current().is_none())
    {
        ui.label(text(i18n::ALL_DONE, theme::VALUE, theme::in_tune()));
        return;
    }
    ui.label(text(i18n::key_name(state.key), theme::VALUE, theme::text()));
    let fresh = state.reading.as_ref().filter(|r| !r.stale);
    let old = state.reading.as_ref().filter(|r| r.stale);
    if let Some(r) = fresh.or(old) {
        let dim = |c: Color32| if r.stale { c.gamma_multiply(0.5) } else { c };
        let color = theme::offset_color(r.cents, theme::TOLERANCE_CENTS);
        let in_tune = r.cents.abs() <= theme::TOLERANCE_CENTS;
        // The right pitch on average is not enough when the strings disagree.
        let apart = match state.settled.as_ref().map(|m| Spread::of(&m.chorus)) {
            Some(Spread::Cents(c)) if in_tune && c > SPREAD_TOLERANCE_CENTS => Some(c),
            _ => None,
        };
        let (verb, color, cents) = match (apart, in_tune, r.cents < 0.0) {
            (Some(c), ..) => (i18n::STRINGS_APART, theme::high(), c),
            (_, true, _) => (i18n::IN_TUNE, color, r.cents),
            (_, _, true) => (i18n::TOO_LOW, color, r.cents),
            _ => (i18n::TOO_HIGH, color, r.cents),
        };
        ui.label(text(verb, theme::VERB, dim(color)));
        ui.label(text(i18n::by_cents(cents), theme::VALUE, dim(theme::text())));
    } else {
        let verb = if state.rejection.is_some() { i18n::NO_READING } else { i18n::STRIKE_KEY };
        ui.label(text(verb, theme::VERB, theme::text()));
    }
    let hint = match state.rejection {
        Some(r) => i18n::rejection(r),
        None if state.listening => i18n::LISTENING,
        None if old.is_some() => i18n::LAST_READING,
        None if state.curve.measured_keys == 0 => i18n::TYPICAL_CURVE,
        None => i18n::OWN_CURVE,
    };
    ui.label(text(hint, theme::BODY, theme::muted()));
}

/// Small buttons out of the way: for the reading above them and for the virtual piano.
fn corner(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    let corner = ui.max_rect();
    let place = Rect::from_min_max(pos2(corner.left(), corner.bottom() - 30.0), corner.max);
    child(ui, place, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
            let name = text(i18n::REPORT, theme::SMALL, theme::muted());
            if state.can_report && ui.small_button(name).on_hover_text(i18n::REPORT_HELP).clicked()
            {
                intents.push(Intent::Report);
            }
            if state.source == Source::Synth
                && let (Screen::Tune, Some(work)) = (state.screen, &state.work)
            {
                screens::test_buttons(ui, work, intents);
            }
        });
    });
}

fn meter(ui: &mut Ui, state: &State) {
    let area = ui.max_rect();
    let reading = state.reading.as_ref();
    // Opacity shows how sure the reading is.
    let opacity = reading
        .map_or(0.0, |r| (0.35 + 0.65 * r.confidence as f32) * if r.stale { 0.4 } else { 1.0 });
    let strobe = Rect::from_min_max(pos2(area.left(), area.bottom() - 12.0), area.max);
    let label = pos2(area.center().x, strobe.top() - 16.0);
    let dial = Rect::from_min_max(area.min, pos2(area.right(), label.y - 12.0));
    widgets::needle(ui.painter(), dial, &state.needle, theme::TOLERANCE_CENTS, opacity);
    widgets::strobe(ui.painter(), strobe, state.strobe_phase, opacity);
    let value = reading.map_or(i18n::NO_READING.into(), |r| i18n::hz_and_cents(r.hz, r.cents));
    let color = if opacity > 0.4 { theme::text() } else { theme::muted() };
    ui.painter().text(label, Align2::CENTER_CENTER, &value, theme::font(theme::BODY + 1.0), color);
    widgets::describe(ui, area, "meter", &value);
}

fn chorus(ui: &mut Ui, state: &mut State) {
    ui.label(text(i18n::CHORUS, theme::BODY, theme::muted()));
    let (mut marks, mut line) = (Vec::new(), String::new());
    if let Some(m) = &state.settled {
        let c = &m.chorus;
        marks = c.pitches_hz.iter().map(|f| state.curve.offset_cents(m.key, *f)).collect();
        line = match c.spread_cents() {
            _ if c.sounding == 1 => i18n::ONE_STRING.into(),
            Some(s) if c.is_resolved() => i18n::spread(s),
            Some(s) => format!(
                "{}. {}",
                i18n::strings_visible(c.pitches_hz.len(), c.sounding),
                i18n::spread(s)
            ),
            None => i18n::CHORUS_MERGED.into(),
        };
    }
    let area = ui.available_rect_before_wrap();
    let picture = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - 34.0));
    widgets::zoom(ui, picture, &mut state.zoom, &marks);
    let below = Rect::from_min_max(pos2(area.left(), picture.bottom() + 12.0), area.max);
    child(ui, below, |ui| ui.label(text(line, theme::BODY, theme::text())));
}

pub(crate) fn toggle_far(state: &mut State, intents: &mut Vec<Intent>) {
    state.settings.far = !state.settings.far;
    intents.push(Intent::SaveSettings);
}

fn toggle_light(state: &mut State, intents: &mut Vec<Intent>) {
    state.settings.light = !state.settings.light;
    intents.push(Intent::SaveSettings);
}

fn toggle_sounds(state: &mut State, intents: &mut Vec<Intent>) {
    state.settings.sounds = !state.settings.sounds;
    intents.push(Intent::SaveSettings);
}

/// Pressed just now, not held: a foot stays on a pedal longer than a finger on a key.
fn struck(ui: &Ui, keys: &[egui::Key]) -> bool {
    let fresh = |e: &egui::Event| matches!(e, egui::Event::Key { key, pressed: true, repeat: false, .. } if keys.contains(key));
    ui.input(|i| i.events.iter().any(fresh))
}

/// Page-turning pedals send one of these pairs, depending on the model and its mode.
const PEDAL_NEXT: [egui::Key; 3] =
    [egui::Key::PageDown, egui::Key::ArrowRight, egui::Key::ArrowDown];
const PEDAL_BACK: [egui::Key; 3] = [egui::Key::PageUp, egui::Key::ArrowLeft, egui::Key::ArrowUp];

/// Confirms what the card waits for. After a stop the pin has to be looked at, so a foot or
/// a pad is not enough (ADR 0009, 0011): only someone `at_the_screen` can go on.
pub(crate) fn go_on(state: &State, at_the_screen: bool, intents: &mut Vec<Intent>) {
    let Some(w) = state.tuned() else { return };
    if w.order().is_none() || w.is_stopped() && at_the_screen {
        intents.push(Intent::Confirm);
    } else if w.failed().is_some() {
        intents.push(Intent::RedoKey);
    }
}

/// One thing at a time, the topmost first.
pub(crate) fn close_topmost(state: &mut State) {
    if state.tutorial.take().is_none() {
        state.sheet = false;
    }
}

fn tuning_keys(ui: &Ui, state: &mut State, intents: &mut Vec<Intent>) {
    if struck(ui, &[egui::Key::D]) {
        toggle_sounds(state, intents);
    }
    if struck(ui, &[egui::Key::W]) {
        toggle_far(state, intents);
    }
    if struck(ui, &PEDAL_BACK) {
        intents.push(Intent::RepeatSignal);
    }
    let (space, pedal) = (struck(ui, &[egui::Key::Space]), struck(ui, &PEDAL_NEXT));
    if space || pedal {
        go_on(state, space, intents);
    }
}

fn keys_pressed(ui: &Ui, state: &mut State, intents: &mut Vec<Intent>) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let pressed = |key| ui.input(|i| i.key_pressed(key));
    if pressed(egui::Key::I) {
        state.tutorial = if state.tutorial.is_some() { None } else { Some(0) };
    }
    if pressed(egui::Key::Escape) {
        close_topmost(state);
    }
    if state.tutorial.is_some() {
        return;
    }
    if pressed(egui::Key::S) {
        state.sheet = !state.sheet;
    }
    if pressed(egui::Key::Z) && state.can_report {
        intents.push(Intent::Report);
    }
    if pressed(egui::Key::M) {
        toggle_light(state, intents);
    }
    if pressed(egui::Key::F) {
        state.grid = !state.grid;
    }
    if state.screen == Screen::Tune {
        return tuning_keys(ui, state, intents);
    }
    if pressed(egui::Key::P) {
        state.settings.staff_hidden = !state.settings.staff_hidden;
        intents.push(Intent::SaveSettings);
    }
    let by = ui.input(|i| {
        i16::from(i.key_pressed(egui::Key::ArrowRight))
            - i16::from(i.key_pressed(egui::Key::ArrowLeft))
    });
    if by != 0 {
        intents.extend(state.neighbour(by).map(Intent::SelectKey));
    }
}
