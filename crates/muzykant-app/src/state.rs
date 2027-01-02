//! What the window shows. Plain data, so tests can set any situation up without sound.

use crate::{
    engine::{Event, Probe, Report, Row, Task},
    i18n,
    input::Source,
    keeper::Since,
    pace::Pace,
    pad,
    session::Session,
    signal::Cue,
    staff::Flight,
    update::Update,
    widgets::{Needle, Offsets, Waterfall},
    work::Work,
};
use muzykant_core::{
    KeyIndex, KeyRange, Measurement, Rejection, StringMap, TargetCurve, cents_between,
    diagnosis::Diagnosis,
    display::{COLUMNS, SpectrumRow, ZOOM_COLUMNS},
    job::Job,
    mic::{Fitness, ForkReport, SpeakerReport, fitness},
};
use muzykant_store::{NewPiano, Piano, Settings};

/// Last known reading of the current key.
#[derive(Clone, Debug)]
pub struct Reading {
    pub hz: f64,
    /// Distance from the target curve.
    pub cents: f64,
    pub confidence: f64,
    /// The tone is gone; the value is history.
    pub stale: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Meter,
    Profile,
    /// The meter, but the app decides which key comes next.
    Guide,
    Summary,
    Checklist,
    /// What tuning has changed.
    Outcome,
    /// The meter with an action card.
    Tune,
    /// Tests of the microphone.
    Microphone,
}

/// Tests of the chosen microphone.
#[derive(Debug)]
pub struct MicTest {
    /// What is written on the fork.
    pub fork_hz: f64,
    /// Which test is on and how far it is, from 0 to 1.
    pub running: Option<(Probe, f32)>,
    pub speaker: Option<SpeakerReport>,
    pub fork: Option<ForkReport>,
}

impl Default for MicTest {
    fn default() -> Self {
        Self { fork_hz: 440.0, running: None, speaker: None, fork: None }
    }
}

/// Keys that were tuned, before and after.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub before: Offsets,
    pub after: Offsets,
}

/// Piano profile being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    pub id: Option<i64>,
    pub name: String,
    pub model: String,
    pub notes: String,
    pub a4_hz: f64,
    /// First key with two strings, with three, and with plain wire.
    pub two: u8,
    pub three: u8,
    pub plain: u8,
    pub keys: KeyRange,
    /// Kept as it is unless the numbers above are changed.
    map: StringMap,
}

impl Form {
    pub fn new(a4_hz: f64) -> Self {
        let (name, model, notes) = Default::default();
        Self::fill(None, NewPiano { name, model, notes, a4_hz, map: StringMap::default() })
    }

    pub fn edit(piano: &Piano) -> Self {
        Self::fill(Some(piano.id), piano.profile.clone())
    }

    fn fill(id: Option<i64>, p: NewPiano) -> Self {
        let (two, three, plain) = Self::borders(&p.map);
        Self {
            id,
            name: p.name,
            model: p.model,
            notes: p.notes,
            a4_hz: p.a4_hz,
            two,
            three,
            plain,
            keys: p.map.keys,
            map: p.map,
        }
    }

    fn borders(map: &StringMap) -> (u8, u8, u8) {
        let first = |n| KeyIndex::all().find(|k| map.strings(*k) >= n).map_or(88, KeyIndex::get);
        (first(2), first(3), map.first_plain().get())
    }

    pub fn is_complete(&self) -> bool {
        !self.name.trim().is_empty()
    }

    pub fn profile(&self) -> NewPiano {
        let mut map = self.map.clone();
        if Self::borders(&map) != (self.two, self.three, self.plain) {
            for key in KeyIndex::all() {
                let k = key.get();
                map.set_strings(key, 1 + u8::from(k >= self.two) + u8::from(k >= self.three));
            }
            if let Some(key) = KeyIndex::new(self.plain) {
                map.set_first_plain(key);
            }
        }
        map.keys = self.keys;
        NewPiano {
            name: self.name.trim().into(),
            model: self.model.trim().into(),
            notes: self.notes.trim().into(),
            a4_hz: self.a4_hz,
            map,
        }
    }
}

pub struct State {
    pub screen: Screen,
    pub form: Form,
    pub pianos: Vec<Piano>,
    pub session: Option<Session>,
    /// Last key saved in this session and its offset.
    pub last_saved: Option<(KeyIndex, f64)>,
    pub summary: Option<Box<Diagnosis>>,
    /// The same piano some time before.
    pub since: Option<Box<Since>>,
    pub pace: Pace,
    /// What is to be tuned; chosen before the work begins.
    pub job: Job,
    pub checks: [bool; i18n::CHECKLIST.len()],
    pub work: Option<Work>,
    pub outcome: Option<Box<Outcome>>,
    pub key: KeyIndex,
    pub sounding: u8,
    pub map: StringMap,
    pub curve: TargetCurve,
    pub source: Source,
    pub microphones: Vec<String>,
    pub reading: Option<Reading>,
    /// Last settled measurement of the current key.
    pub settled: Option<Measurement>,
    pub rejection: Option<Rejection>,
    pub listening: bool,
    /// Offsets measured since the start, for the key map.
    pub offsets: [Option<f64>; KeyIndex::COUNT],
    pub needle: Needle,
    pub spectrum: Vec<f32>,
    /// What the top of the spectrum stands for.
    pub top_db: f32,
    pub flight: Flight,
    /// Frequency lines over the waterfall.
    pub grid: bool,
    pub sheet: bool,
    pub settings: Settings,
    /// Step of the tutorial, while it is open.
    pub tutorial: Option<usize>,
    pub waterfall: Waterfall,
    pub zoom: Waterfall,
    pub strobe_phase: f32,
    /// The last strike is at hand and can be reported as wrong.
    pub can_report: bool,
    /// Problem with the input, already in words.
    pub notice: Option<String>,
    /// Why there are no signals.
    pub speaker_problem: Option<String>,
    pub mic: MicTest,
    /// Number of the running program.
    pub version: String,
    pub update: Update,
    /// Name of the microphone that is being heard, also when it is the default one.
    pub microphone: Option<String>,
    /// Presses of the pad that have not been carried out yet.
    pub pad: Vec<pad::Button>,
    pub pad_connected: bool,
    pub dropouts: u64,
    pub frame_p95_ms: Option<f32>,
}

/// What the user asked for. The app carries it out.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    SelectKey(KeyIndex),
    SetSounding(u8),
    SetKeyboard(KeyRange),
    SaveSettings,
    SelectSource(Source),
    Show(Screen),
    /// Start or resume a run on the piano in the form.
    Begin,
    Skip,
    TakeBack,
    Finish,
    /// Get ready to tune the piano in the form.
    PrepareTuning,
    StartTuning,
    /// Mutes and lever are in place, or the pin has been checked after a stop.
    Confirm,
    SkipString,
    RedoKey,
    EndTuning,
    /// Lets the user hear what a signal sounds like.
    Play(Cue),
    /// `None` gives the test up.
    CheckMicrophone(Option<Probe>),
    /// Ask whether there is a newer version.
    LookForUpdate,
    /// The last reading looks wrong.
    Report,
    /// Plays the last signal once more.
    RepeatSignal,
    /// Only with the virtual piano.
    TestStrike,
    TestTurn,
}

impl State {
    pub fn new(key: KeyIndex, a4_hz: f64, source: Source) -> Self {
        let map = StringMap::default();
        Self {
            screen: Screen::default(),
            form: Form::new(a4_hz),
            pianos: Vec::new(),
            session: None,
            last_saved: None,
            summary: None,
            since: None,
            pace: Pace::default(),
            job: Job::default(),
            checks: Default::default(),
            work: None,
            outcome: None,
            key,
            sounding: map.strings(key),
            map,
            curve: TargetCurve::typical(a4_hz),
            source,
            microphones: Vec::new(),
            reading: None,
            settled: None,
            rejection: None,
            listening: false,
            offsets: [None; KeyIndex::COUNT],
            needle: Needle::default(),
            spectrum: vec![0.0; COLUMNS],
            top_db: 0.0,
            flight: Flight::default(),
            grid: true,
            sheet: false,
            settings: Settings::default(),
            tutorial: None,
            waterfall: Waterfall::new("waterfall", COLUMNS, 360),
            zoom: Waterfall::new("zoom", ZOOM_COLUMNS, 90),
            strobe_phase: 0.0,
            can_report: false,
            notice: None,
            speaker_problem: None,
            mic: MicTest::default(),
            version: String::new(),
            update: Update::default(),
            microphone: None,
            pad: Vec::new(),
            pad_connected: false,
            dropouts: 0,
            frame_p95_ms: None,
        }
    }

    pub fn task(&self) -> Task {
        let task = Task::new(&self.curve, self.key, self.sounding);
        match self.tuned() {
            Some(w) => {
                let target_hz = w.target_hz();
                Task { target_hz, zoom_hz: task.zoom_hz * target_hz / task.target_hz, ..task }
            }
            None => task,
        }
    }

    /// Ends the work. With nothing tuned there is nothing to show either.
    pub fn close_work(&mut self) -> Option<Work> {
        let work = self.work.take()?;
        let after = work.results();
        let mut before = [None; KeyIndex::COUNT];
        for k in self.summary.iter().flat_map(|d| &d.keys) {
            let i = k.key.slot();
            before[i] = after[i].map(|_| work.curve.offset_cents(k.key, k.f1_hz));
        }
        let any = after.iter().any(Option::is_some);
        self.outcome = any.then(|| Box::new(Outcome { before, after }));
        self.screen = if any { Screen::Outcome } else { Screen::Meter };
        self.select_key(self.key);
        Some(work)
    }

    /// The work in progress, while it is on screen and has something to tune.
    pub fn tuned(&self) -> Option<&Work> {
        self.work.as_ref().filter(|w| self.screen == Screen::Tune && w.key().is_some())
    }

    /// Offset from what the string is meant to be now: the curve or the first string.
    pub fn offset_cents(&self, key: KeyIndex, f1_hz: f64) -> f64 {
        match self.tuned() {
            Some(w) => cents_between(f1_hz, w.target_hz()),
            None => self.curve.offset_cents(key, f1_hz),
        }
    }

    pub fn select_key(&mut self, key: KeyIndex) {
        let key = self.map.keys.nearest(key);
        self.key = key;
        self.sounding = self.map.strings(key);
        self.forget_reading();
    }

    /// Neighbour of the chosen key, if the keyboard goes that far. While tuning, only keys
    /// that are to be tuned count.
    pub fn neighbour(&self, by: i16) -> Option<KeyIndex> {
        if let (Screen::Tune, Some(w)) = (self.screen, &self.work) {
            return w.neighbour(self.key, by);
        }
        self.key.offset(by).filter(|k| self.map.keys.contains(*k))
    }

    pub fn set_keyboard(&mut self, keys: KeyRange) {
        self.map.keys = keys;
        if self.form.id.is_none() {
            self.form.keys = keys;
        }
        if !keys.contains(self.key) {
            self.select_key(self.key);
        }
    }

    pub fn set_sounding(&mut self, sounding: u8) {
        self.sounding = sounding;
        self.forget_reading();
    }

    /// What an earlier test said about the microphone in use.
    pub fn is_microphone_fit(&self) -> Option<bool> {
        self.settings.is_microphone_fit(self.microphone.as_ref()?)
    }

    /// Keeps the outcome of a finished test. Returns whether there is anything to save.
    pub fn remember_microphone(&mut self) -> bool {
        let fit = match fitness(self.mic.speaker.as_ref(), self.mic.fork.as_ref()) {
            Fitness::Good | Fitness::SpeakerInDoubt => true,
            Fitness::Bad => false,
            Fitness::NeedsSpeaker | Fitness::NeedsFork => return false,
        };
        if let Some(name) = &self.microphone {
            self.settings.remember_microphone(name, fit);
        }
        self.microphone.is_some()
    }

    fn forget_reading(&mut self) {
        self.reading = None;
        self.settled = None;
        self.rejection = None;
        self.listening = false;
        self.needle = Needle::default();
        self.zoom.clear();
    }

    pub fn apply_row(&mut self, row: Row) {
        match row {
            Row::Spectrum(SpectrumRow { levels, top_db, heard }) => {
                self.top_db = top_db;
                self.flight.advance(heard);
                for (shown, new) in self.spectrum.iter_mut().zip(&levels) {
                    // Rises at once, falls slowly, like any level meter.
                    *shown = new.max(*shown * 0.9 + new * 0.1);
                }
                self.waterfall.push(levels);
            }
            Row::Zoom(z) => {
                self.zoom.push(z.levels);
                self.strobe_phase = z.phase;
            }
        }
    }

    pub fn apply_event(&mut self, event: Event) {
        match event {
            Event::Onset => {
                self.flight.on_strike();
                self.listening = true;
                self.rejection = None;
            }
            Event::Live(key, Ok(m)) if key == self.key => self.show(&m),
            Event::Live(..) => {}
            Event::Settled { task, result, .. } if task == self.task() => {
                self.listening = false;
                match result {
                    Ok(m) => {
                        self.show(&m);
                        self.offsets[m.key.slot()] = Some(self.curve.offset_cents(m.key, m.f1_hz));
                        self.settled = Some(m);
                        self.rejection = None;
                    }
                    Err(e) => {
                        self.rejection = Some(e);
                        // A failed strike must not leave a fresh-looking number behind.
                        self.fade();
                    }
                }
            }
            Event::Settled { .. } => {}
            Event::Checking(part) => {
                if let Some((_, shown)) = &mut self.mic.running {
                    *shown = part;
                }
            }
            // A test that was given up may still have been judged.
            Event::Checked(_) if self.mic.running.is_none() => {}
            Event::Checked(report) => {
                self.mic.running = None;
                match report {
                    Report::Speaker(r) => self.mic.speaker = Some(r),
                    Report::Fork(r) => self.mic.fork = Some(r),
                }
            }
            Event::Faded | Event::End => {
                self.listening = false;
                self.fade();
            }
        }
    }

    fn show(&mut self, m: &Measurement) {
        let cents = self.offset_cents(m.key, m.f1_hz);
        self.reading = Some(Reading { hz: m.f1_hz, cents, confidence: m.confidence, stale: false });
        self.needle.aim(cents);
    }

    fn fade(&mut self) {
        if let Some(r) = &mut self.reading {
            r.stale = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Source;
    use muzykant_core::{Chorus, DSP_VERSION};

    fn measurement(key: KeyIndex, f1_hz: f64) -> Measurement {
        Measurement {
            key,
            f1_hz,
            b: Some(7e-4),
            uncertainty_cents: 0.1,
            confidence: 0.9,
            partials: Vec::new(),
            chorus: Chorus { sounding: 1, pitches_hz: Vec::new(), resolution_cents: 0.0 },
            dsp_version: DSP_VERSION,
        }
    }

    #[test]
    fn untouched_map_survives_the_form_and_a_changed_one_is_rebuilt() {
        let mut map = StringMap::default();
        // Not expressible with three borders.
        map.set_strings(KeyIndex::A4, 2);
        let profile = NewPiano {
            name: "Salon".into(),
            model: String::new(),
            notes: String::new(),
            a4_hz: 440.0,
            map: map.clone(),
        };
        let mut form = Form::edit(&Piano { id: 3, profile });
        assert_eq!(form.profile().map, map);
        (form.two, form.three, form.plain) = (11, 30, 29);
        let built = form.profile().map;
        let strings = |k| built.strings(KeyIndex::new(k).unwrap());
        assert_eq!([10, 11, 29, 30, 49].map(strings), [1, 2, 2, 3, 3]);
        assert_eq!(built.first_plain().get(), 29);
    }

    #[test]
    fn a_reading_of_the_previous_key_is_ignored() {
        let mut s = State::new(KeyIndex::A4, 440.0, Source::Synth);
        let old = s.task();
        s.select_key(KeyIndex::new(50).unwrap());
        let result = Ok(measurement(KeyIndex::A4, 439.0));
        s.apply_event(Event::Live(KeyIndex::A4, result.clone()));
        s.apply_event(Event::Settled { task: old, result, audio: Vec::new() });
        assert!(s.reading.is_none() && s.offsets.iter().all(Option::is_none));
    }

    #[test]
    fn rejected_strike_keeps_the_old_offset_and_marks_it_old() {
        let mut s = State::new(KeyIndex::A4, 440.0, Source::Synth);
        let settled = |task, result| Event::Settled { task, result, audio: Vec::new() };
        s.apply_event(settled(s.task(), Ok(measurement(KeyIndex::A4, 439.0))));
        let before = s.offsets[48].unwrap();
        s.apply_event(settled(s.task(), Err(Rejection::NoTone)));
        assert_eq!(s.offsets[48], Some(before));
        assert!(s.reading.as_ref().unwrap().stale);
        assert_eq!(s.rejection, Some(Rejection::NoTone));
    }
}
