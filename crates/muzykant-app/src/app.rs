use crate::{
    engine::{Engine, Event},
    i18n,
    input::{self, Input, Source},
    keeper::{Command, Keeper, Reply},
    session::Session,
    state::{Form, Intent, Screen, State},
    theme, view,
    work::Work,
};
use eframe::egui;
use muzykant_core::{
    KeyIndex, Measurement, StringIndex, TargetCurve,
    diagnosis::Advice,
    tuning::{Op, Order},
};
use muzykant_store::Piano;
use std::{path::PathBuf, sync::atomic::Ordering};

pub struct Options {
    pub source: Source,
    pub key: KeyIndex,
    pub a4_hz: f64,
    pub show_frame_time: bool,
    /// Folder with the database and recordings.
    pub folder: PathBuf,
}

pub struct App {
    state: State,
    running: Option<(Input, Engine)>,
    keeper: Keeper,
    frames: Option<FrameTimes>,
}

impl App {
    pub fn new(ctx: &egui::Context, options: Options) -> Self {
        theme::apply(ctx);
        let repaint = ctx.clone();
        let mut app = Self {
            keeper: Keeper::start(options.folder, move || repaint.request_repaint()),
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
            let mut synth = input::lock(synth);
            synth.hold = self.state.screen == Screen::Tune;
            if let Some(task) = self.state.tuned().and_then(Work::task) {
                let string = usize::from(task.string.get()) - 1;
                synth.play(task.key, std::array::from_fn(|i| i == string));
            } else {
                let n = usize::from(self.state.sounding);
                synth.play(self.state.key, std::array::from_fn(|i| i < n));
            }
        }
    }

    fn carry_out(&mut self, ctx: &egui::Context, intent: Intent) {
        match intent {
            Intent::SelectKey(key) => {
                if let (Screen::Guide, Some(s)) = (self.state.screen, &mut self.state.session) {
                    s.go_to(key);
                }
                if let (Screen::Tune, Some(w)) = (self.state.screen, &mut self.state.work) {
                    self.state.notice = (!w.has(key)).then(|| i18n::NOT_IN_JOB.into());
                    w.go_to(key);
                    self.follow_work();
                } else {
                    self.state.select_key(key);
                }
            }
            Intent::SetKeyboard(keyboard) => {
                self.state.set_keyboard(keyboard);
                self.state.settings.keyboard = keyboard;
                self.keep(Command::SaveSettings(self.state.settings));
            }
            Intent::SaveSettings => self.keep(Command::SaveSettings(self.state.settings)),
            Intent::SetSounding(n) => self.state.set_sounding(n),
            Intent::SelectSource(source) => return self.start(ctx, source),
            Intent::Show(screen) => {
                self.state.screen = screen;
                self.state.notice = None;
                // The number of sounding strings was set for tuning.
                self.state.select_key(self.state.key);
            }
            Intent::Begin => {
                let form = &self.state.form;
                let command = Command::Begin {
                    id: form.id,
                    profile: form.profile(),
                    device: self.state.source.label(),
                };
                self.keep(command);
            }
            Intent::Skip => {
                if let Some(s) = &mut self.state.session
                    && let Some(key) = s.skip()
                {
                    let run = s.run;
                    self.keep(Command::Skip { run, key });
                }
                self.follow_session();
            }
            Intent::TakeBack => {
                if let Some(s) = &mut self.state.session
                    && let Some(key) = s.take_back()
                {
                    let run = s.run;
                    self.state.offsets[key.slot()] = None;
                    self.state.last_saved = None;
                    self.keep(Command::TakeBack { run, key });
                }
                self.follow_session();
            }
            Intent::Finish => {
                if let Some(s) = &self.state.session {
                    let command = Command::Finish { piano: s.piano.clone(), run: s.run };
                    self.keep(command);
                }
            }
            Intent::PrepareTuning => match self.state.form.id {
                Some(piano) => self.keep(Command::Prepare { piano }),
                None => self.state.notice = Some(i18n::TUNING_NEEDS_DIAGNOSIS.into()),
            },
            Intent::StartTuning => {
                let piano = self.state.pianos.iter().find(|p| Some(p.id) == self.state.form.id);
                if let (Some(piano), Some(d)) = (piano, &self.state.summary) {
                    let command = Command::Tune {
                        piano: Box::new(piano.clone()),
                        curve: Box::new(d.curve.clone()),
                        device: self.state.source.label(),
                    };
                    self.keep(command);
                }
            }
            Intent::Confirm => {
                if let Some(w) = &mut self.state.work {
                    w.confirm();
                }
                self.retarget();
                return self.with_synth(|s, _| s.strike());
            }
            Intent::SkipString => {
                if let Some(w) = &mut self.state.work {
                    w.skip();
                }
                self.follow_work();
            }
            Intent::RedoKey => {
                if let Some(w) = &mut self.state.work {
                    w.redo();
                }
                self.follow_work();
            }
            Intent::EndTuning => {
                if let Some(w) = self.state.work.take() {
                    self.keep(Command::EndTuning { run: w.run });
                }
                self.state.screen = Screen::Meter;
                self.state.select_key(self.state.key);
            }
            Intent::TestStrike => self.with_synth(|s, _| s.strike()),
            Intent::TestTurn => self.with_synth(|s, w| {
                if let (Some(task), Some(Order::Turn { op, step_cents, .. })) =
                    (w.task(), w.order())
                {
                    // A hand never does exactly what it is asked.
                    let cents = 0.93 * if op == Op::Tighten { step_cents } else { -step_cents };
                    s.turn(task.key, usize::from(task.string.get()) - 1, cents);
                }
            }),
        }
        self.retarget();
    }

    fn with_synth(&self, act: impl FnOnce(&mut input::SynthControl, &Work)) {
        let synth = self.running.as_ref().and_then(|(input, _)| input.synth.as_ref());
        if let (Some(synth), Some(work)) = (synth, &self.state.work) {
            act(&mut input::lock(synth), work);
        }
    }

    /// Shows what the work asks for: one string alone, or a finished key as a whole.
    fn follow_work(&mut self) {
        if let Some(w) = &self.state.work
            && let Some(key) = w.key()
        {
            let sounding = w.sounding();
            self.state.select_key(key);
            self.state.set_sounding(sounding);
        }
        self.retarget();
    }

    /// While tuning, every strike goes to the guard. Finished strings are saved.
    fn on_tuning_event(&mut self, event: Event, sample_rate: u32) {
        let strike = match &event {
            Event::Settled { task, result, audio } if *task == self.state.task() => {
                Some((result.clone().ok(), audio.clone()))
            }
            _ => None,
        };
        let onset = matches!(event, Event::Onset);
        self.state.apply_event(event);
        let Some(w) = &mut self.state.work else { return };
        if onset {
            w.on_onset();
        }
        let Some((reading, audio)) = strike else { return };
        if w.is_whole() {
            let Some(m) = reading.filter(|m| w.on_whole(m)) else { return };
            let (run, passed) = (w.run, !w.is_whole());
            self.state.notice = None;
            let measurement = Box::new(m);
            self.keep(Command::Strike { run, string: None, measurement, sample_rate, audio });
            if passed {
                self.follow_work();
            }
            return;
        }
        let Some(action) = w.on_strike(reading.as_ref().map(|m| m.f1_hz)) else { return };
        let run = w.run;
        self.keep(Command::Action { run, action });
        if let (None, Some(m)) = (action.stopped, reading) {
            self.state.notice = None;
            let (string, measurement) = (Some(action.string), Box::new(m));
            self.keep(Command::Strike { run, string, measurement, sample_rate, audio });
            self.follow_work();
        }
    }

    fn keep(&mut self, command: Command) {
        // The keeper has already said why it stopped, unless it has just died.
        if !self.keeper.send(command) && self.state.notice.is_none() {
            self.state.notice = Some(i18n::store_failed("—"));
        }
    }

    /// Shows the key the session asks for.
    fn follow_session(&mut self) {
        if let Some(key) = self.state.session.as_ref().and_then(Session::current) {
            self.state.select_key(key);
        }
        self.retarget();
    }

    /// During a guided pass a settled reading is saved at once and the next key comes up.
    fn on_event(&mut self, event: Event, sample_rate: u32) {
        if self.state.tuned().is_some() {
            return self.on_tuning_event(event, sample_rate);
        }
        let reading = match &event {
            Event::Settled { task, result: Ok(m), audio }
                if self.state.screen == Screen::Guide && *task == self.state.task() =>
            {
                Some((Box::new(m.clone()), audio.clone()))
            }
            _ => None,
        };
        self.state.apply_event(event);
        let Some((measurement, audio)) = reading else { return };
        let Some(s) = &mut self.state.session else { return };
        if s.accept(&measurement) {
            let (run, key) = (s.run, measurement.key);
            self.state.notice = None;
            self.state.last_saved =
                Some((key, self.state.curve.offset_cents(key, measurement.f1_hz)));
            self.keep(Command::Strike { run, string: None, measurement, sample_rate, audio });
            self.follow_session();
        }
    }

    fn begin(
        &mut self,
        ctx: &egui::Context,
        piano: Piano,
        run: i64,
        readings: &[Measurement],
        skipped: &[KeyIndex],
    ) {
        let state = &mut self.state;
        let new_pitch = state.curve.a4_hz != piano.profile.a4_hz;
        state.map = piano.profile.map.clone();
        state.curve = TargetCurve::typical(piano.profile.a4_hz);
        state.offsets = [None; KeyIndex::COUNT];
        for m in readings {
            state.offsets[m.key.slot()] = Some(state.curve.offset_cents(m.key, m.f1_hz));
        }
        let done: Vec<_> = readings.iter().map(|m| m.key).collect();
        state.form = Form::edit(&piano);
        state.session = Some(Session::new(piano, run, &done, skipped));
        state.last_saved = None;
        state.screen = Screen::Guide;
        if new_pitch {
            // The spectrum columns are laid out for the pitch of A4.
            self.start(ctx, self.state.source.clone());
        }
        self.follow_session();
    }

    fn start_tuning(
        &mut self,
        ctx: &egui::Context,
        piano: Piano,
        run: i64,
        curve: TargetCurve,
        done: &[(KeyIndex, StringIndex, f64)],
    ) {
        let state = &mut self.state;
        let new_pitch = state.curve.a4_hz != curve.a4_hz;
        state.map = piano.profile.map.clone();
        state.curve = curve.clone();
        state.offsets = [None; KeyIndex::COUNT];
        for (key, _, hz) in done {
            state.offsets[key.slot()] = Some(curve.offset_cents(*key, *hz));
        }
        let states = state.summary.as_ref().map_or(&[][..], |d| &d.keys);
        state.work = Some(Work::new(piano, run, curve, state.job, states, done));
        state.screen = Screen::Tune;
        if new_pitch {
            self.start(ctx, self.state.source.clone());
        }
        self.follow_work();
    }

    fn on_reply(&mut self, ctx: &egui::Context, reply: Reply) {
        match reply {
            Reply::Settings(s) => {
                self.state.settings = s;
                // A piano chosen in the meantime knows its own keyboard.
                if self.state.session.is_none() && self.state.work.is_none() {
                    self.state.set_keyboard(s.keyboard);
                    self.retarget();
                }
            }
            Reply::Pianos(p) => self.state.pianos = p,
            Reply::Begun { piano, run, readings, skipped } => {
                self.begin(ctx, *piano, run, &readings, &skipped);
            }
            Reply::NotSaved { key, string: Some(string), reason } => {
                self.state.notice = Some(i18n::not_saved(key, &reason));
                if let Some(w) = &mut self.state.work {
                    w.reopen(key, string);
                }
                self.follow_work();
            }
            Reply::NotSaved { key, string: None, reason } => {
                if let Some(s) = &mut self.state.session {
                    s.reopen(key);
                }
                self.state.offsets[key.slot()] = None;
                self.state.last_saved = None;
                self.state.notice = Some(i18n::not_saved(key, &reason));
                self.follow_session();
            }
            Reply::Finished(d) => {
                self.state.curve = d.curve.clone();
                for k in &d.keys {
                    self.state.offsets[k.key.slot()] = Some(k.offset_cents);
                }
                self.state.summary = Some(d);
                self.state.session = None;
                self.state.screen = Screen::Summary;
                self.state.select_key(self.state.key);
                self.retarget();
            }
            Reply::Prepared { piano, diagnosis } => {
                self.state.form = Form::edit(&piano);
                self.state.checks = Default::default();
                self.state.notice = None;
                self.state.screen = match diagnosis.advice {
                    Advice::FineTuning => Screen::Checklist,
                    // The summary says why not.
                    Advice::PitchRaiseFirst | Advice::CallTechnician => Screen::Summary,
                };
                self.state.summary = Some(diagnosis);
            }
            Reply::NotDiagnosed => self.state.notice = Some(i18n::TUNING_NEEDS_DIAGNOSIS.into()),
            Reply::Tuning { piano, run, curve, done } => {
                self.start_tuning(ctx, *piano, run, *curve, &done);
            }
            Reply::NothingToShow => self.state.notice = Some(i18n::NOTHING_MEASURED.into()),
            Reply::Failed(reason) => self.state.notice = Some(i18n::store_failed(&reason)),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some((input, engine)) = &self.running {
            for row in engine.rows.try_iter() {
                self.state.apply_row(row);
            }
            self.state.dropouts = input.dropouts.load(Ordering::Relaxed);
            let sample_rate = input.sample_rate;
            let events: Vec<_> = engine.events.try_iter().collect();
            for event in events {
                self.on_event(event, sample_rate);
            }
        }
        let replies: Vec<_> = self.keeper.replies.try_iter().collect();
        for reply in replies {
            self.on_reply(&ctx, reply);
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
