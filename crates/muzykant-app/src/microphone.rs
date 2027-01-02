//! The screen that tests the microphone.

use crate::{
    engine::Probe,
    i18n,
    state::{Intent, State},
    theme,
    view::{source_picker, text},
};
use eframe::egui::{Color32, DragValue, ProgressBar, ScrollArea, Ui};
use muzykant_core::mic::{Fault, Fitness, ForkReport, SCALE_HZ, SpeakerReport, fitness};

pub fn show(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space(theme::GAP);
        ui.label(text(i18n::MIC_TEST, theme::VALUE, theme::text()));
        ui.label(text(i18n::MIC_HELP, theme::BODY, theme::muted()));
        ui.add_space(theme::GAP);
        ui.horizontal(|ui| {
            let picker = source_picker(ui, state, 190.0, intents);
            let label = ui.label(text(i18n::INPUT, theme::BODY, theme::text()));
            picker.labelled_by(label.id);
        });
        if let Some(notice) = &state.notice {
            ui.label(text(notice, theme::BODY, theme::high()));
        }
        ui.add_space(theme::GAP);
        let verdict = fitness(state.mic.speaker.as_ref(), state.mic.fork.as_ref());
        let color = match verdict {
            Fitness::Good | Fitness::SpeakerInDoubt => theme::in_tune(),
            Fitness::Bad => theme::stop(),
            Fitness::NeedsSpeaker | Fitness::NeedsFork => theme::text(),
        };
        ui.label(text(i18n::mic_fitness(verdict), theme::VALUE, color));
        let fresh = state.mic.speaker.is_some() || state.mic.fork.is_some();
        if let (false, Some(fit)) = (fresh, state.is_microphone_fit()) {
            ui.label(text(i18n::mic_last_time(fit), theme::BODY, theme::text()));
        }
        ui.add_space(theme::GAP);
        ui.columns(2, |sides| {
            // Columns stretch their text and buttons; a plain vertical layout does not.
            sides[0].vertical(|ui| {
                ui.set_max_width(ui.available_width() - theme::GAP);
                speaker(ui, state, intents);
            });
            sides[1].vertical(|ui| fork(ui, state, intents));
        });
        ui.add_space(theme::GAP * 1.5);
        ui.label(text(i18n::MIC_FIX, theme::BODY, theme::muted()));
    });
}

fn speaker(ui: &mut Ui, state: &State, intents: &mut Vec<Intent>) {
    ui.label(text(i18n::MIC_SPEAKER, theme::VALUE, theme::text()));
    ui.label(text(i18n::MIC_SPEAKER_HELP, theme::BODY, theme::muted()));
    let on = matches!(state.mic.running, Some((Probe::Speaker, _)));
    start(ui, state, on, i18n::MIC_SPEAKER_START, Probe::Speaker, intents);
    if let (Some(report), false) = (&state.mic.speaker, on) {
        faults(ui, &report.faults, false);
        for line in speaker_lines(report) {
            ui.label(text(line, theme::BODY, theme::text()));
        }
    }
}

fn speaker_lines(r: &SpeakerReport) -> Vec<String> {
    let mut lines = vec![i18n::mic_noise(r.noise_db)];
    let (mut heard, mut missing) = (Vec::new(), Vec::new());
    for (hz, level) in SCALE_HZ.iter().zip(&r.scale_db) {
        let side = if level.is_some() { &mut heard } else { &mut missing };
        side.push(format!("{} Hz", i18n::number(*hz, 0)));
    }
    if !heard.is_empty() {
        lines.push(i18n::mic_scale(&heard, &missing));
        if r.scale_db[0].is_none() {
            lines.push(i18n::MIC_BASS.into());
        }
    }
    lines.extend(r.step_db.map(i18n::mic_step));
    lines.extend(r.long_db.map(i18n::mic_long));
    lines
}

fn fork(ui: &mut Ui, state: &mut State, intents: &mut Vec<Intent>) {
    ui.label(text(i18n::MIC_FORK, theme::VALUE, theme::text()));
    ui.label(text(i18n::MIC_FORK_HELP, theme::BODY, theme::muted()));
    let on = matches!(state.mic.running, Some((Probe::Fork(_), _)));
    ui.horizontal(|ui| {
        let hz = DragValue::new(&mut state.mic.fork_hz)
            .range(200.0..=1100.0)
            .speed(0.1)
            .custom_formatter(|v, _| i18n::number(v, 1))
            .custom_parser(|s| s.replace(',', ".").trim().parse().ok());
        let field = ui.add_enabled(!on, hz);
        let label = ui.label(text(i18n::MIC_FORK_HZ, theme::BODY, theme::text()));
        field.labelled_by(label.id);
    });
    start(ui, state, on, i18n::MIC_FORK_START, Probe::Fork(state.mic.fork_hz), intents);
    if let (Some(report), false) = (&state.mic.fork, on) {
        faults(ui, &report.faults, true);
        for line in fork_lines(report) {
            ui.label(text(line, theme::BODY, theme::text()));
        }
    }
}

fn fork_lines(r: &ForkReport) -> Vec<String> {
    let mut lines = Vec::new();
    lines.extend(r.hz.zip(r.cents).map(|(hz, cents)| i18n::mic_pitch(hz, cents)));
    lines.extend(r.fade_db_per_s.map(i18n::mic_fade));
    lines
}

/// One button to start, or the progress and a button to stop.
fn start(
    ui: &mut Ui,
    state: &State,
    on: bool,
    name: &str,
    probe: Probe,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(theme::GAP * 0.5);
    ui.horizontal(|ui| {
        if on {
            let part = state.mic.running.map_or(0.0, |(_, part)| part);
            if ui.button(i18n::MIC_STOP).clicked() {
                intents.push(Intent::CheckMicrophone(None));
            }
            let bar = ui.add(ProgressBar::new(part).desired_width(260.0).fill(theme::in_flight()));
            ui.label(text(i18n::percent(part), theme::BODY, theme::text()));
            bar.widget_info(|| {
                use eframe::egui::{Role, WidgetInfo};
                WidgetInfo::labeled(Role::ProgressIndicator, true, name)
            });
        } else {
            let free = state.mic.running.is_none();
            if ui.add_enabled(free, eframe::egui::Button::new(name)).clicked() {
                intents.push(Intent::CheckMicrophone(Some(probe)));
            }
        }
    });
    ui.add_space(theme::GAP * 0.5);
}

fn faults(ui: &mut Ui, faults: &[Fault], fork: bool) {
    let say = |ui: &mut Ui, line: String, color: Color32| {
        ui.label(text(line, theme::BODY, color));
    };
    if faults.is_empty() {
        say(ui, i18n::MIC_CLEAN.into(), theme::in_tune());
    }
    for fault in faults {
        say(ui, i18n::mic_fault(*fault, fork), theme::high());
    }
}
