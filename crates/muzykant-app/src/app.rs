use crate::{
    engine::Engine,
    input::{self, Input, Source},
    state::{Intent, State},
    theme, view,
};
use eframe::egui;
use muzykant_core::KeyIndex;
use std::sync::atomic::Ordering;

pub struct Options {
    pub source: Source,
    pub key: KeyIndex,
    pub a4_hz: f64,
    pub show_frame_time: bool,
}

pub struct App {
    state: State,
    running: Option<(Input, Engine)>,
    frames: Option<FrameTimes>,
}

impl App {
    pub fn new(ctx: &egui::Context, options: Options) -> Self {
        theme::apply(ctx);
        let mut app = Self {
            state: State::new(options.key, options.a4_hz, options.source.clone()),
            running: None,
            frames: options.show_frame_time.then(FrameTimes::default),
        };
        app.state.microphones = input::microphones();
        app.start(ctx, options.source);
        app
    }

    fn start(&mut self, ctx: &egui::Context, source: Source) {
        self.running = None;
        self.state.notice = None;
        self.state.dropouts = 0;
        self.state.source = source;
        let state = &mut self.state;
        match input::open(&state.source, state.key, state.curve.a4_hz) {
            Ok((input, samples)) => {
                let ctx = ctx.clone();
                let engine = Engine::start(
                    samples,
                    input.sample_rate,
                    state.curve.a4_hz,
                    state.task(),
                    move || ctx.request_repaint(),
                );
                self.running = Some((input, engine));
                self.retarget();
            }
            Err(problem) => state.notice = Some(problem),
        }
    }

    /// Tells the DSP thread, and the virtual piano if there is one, what is measured now.
    fn retarget(&self) {
        let Some((input, engine)) = &self.running else { return };
        engine.set_task(self.state.task());
        if let Some(synth) = &input.synth {
            let n = usize::from(self.state.sounding);
            input::lock(synth).play(self.state.key, std::array::from_fn(|i| i < n));
        }
    }

    fn carry_out(&mut self, ctx: &egui::Context, intent: Intent) {
        match intent {
            Intent::SelectKey(key) => self.state.select_key(key),
            Intent::SetSounding(n) => self.state.set_sounding(n),
            Intent::SelectSource(source) => return self.start(ctx, source),
        }
        self.retarget();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some((input, engine)) = &self.running {
            for event in engine.events.try_iter() {
                self.state.apply_event(event);
            }
            for row in engine.rows.try_iter() {
                self.state.apply_row(row);
            }
            self.state.dropouts = input.dropouts.load(Ordering::Relaxed);
        }
        if let Some(times) = &mut self.frames {
            times.add(ctx.input(|i| i.unstable_dt), frame.info().cpu_usage);
            self.state.frame_p95_ms = times.p95_ms;
        }
        if self.state.needle.advance(f64::from(ctx.input(|i| i.stable_dt)).min(0.1)) {
            ctx.request_repaint();
        }
        for intent in view::show(ui, &mut self.state) {
            self.carry_out(&ctx, intent);
        }
    }
}

/// Frame intervals of the last ten seconds or so, reported on screen and on stdout.
#[derive(Default)]
struct FrameTimes {
    intervals: Vec<f32>,
    work: Vec<f32>,
    p95_ms: Option<f32>,
}

impl FrameTimes {
    fn add(&mut self, interval_s: f32, work_s: Option<f32>) {
        self.intervals.push(interval_s);
        self.work.extend(work_s);
        if self.intervals.len() < 300 {
            return;
        }
        let p95 = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            let value = v.get(v.len() * 95 / 100).copied().unwrap_or(0.0) * 1e3;
            v.clear();
            value
        };
        let (interval, work) = (p95(&mut self.intervals), p95(&mut self.work));
        println!("frame interval p95 {interval:.1} ms, CPU work p95 {work:.1} ms");
        self.p95_ms = Some(interval);
    }
}
