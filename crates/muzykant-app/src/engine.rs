//! The DSP thread: samples in, finished rows and readings out.

use muzykant_core::{
    KeyIndex, Measurement, Meter, MeterEvent, Rejection, Request, TargetCurve,
    display::{SpectrumRow, SpectrumRows, Zoom, ZoomRow},
    mic::{self, ForkReport, SpeakerReport},
};
use rtrb::Consumer;
use std::{
    sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel},
    time::Duration,
};

pub const ROWS_PER_S: f64 = 60.0;
const ZOOM_ROWS_PER_S: f64 = 30.0;

/// What to listen for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Task {
    pub key: KeyIndex,
    pub sounding: u8,
    /// Expected first partial; the search is centred here.
    pub target_hz: f64,
    pub known_b: Option<f64>,
    /// Centre of the close-up.
    pub zoom_hz: f64,
}

impl Task {
    pub fn new(curve: &TargetCurve, key: KeyIndex, sounding: u8) -> Self {
        Self {
            key,
            sounding,
            target_hz: curve.f1_hz(key),
            known_b: None,
            zoom_hz: curve.partial_hz(key, zoom_partial(key)),
        }
    }

    fn request(&self) -> Request {
        Request {
            key: self.key,
            expected_hz: self.target_hz,
            sounding: self.sounding,
            known_b: self.known_b,
        }
    }
}

/// Higher partials spread the strings further apart, as long as they are loud enough.
pub fn zoom_partial(key: KeyIndex) -> u32 {
    match key.midi() {
        ..36 => 6,
        36..60 => 4,
        60..72 => 2,
        _ => 1,
    }
}

/// A test of the microphone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Probe {
    Speaker,
    /// With the nominal frequency of the fork.
    Fork(f64),
}

impl Probe {
    fn record_s(self) -> f64 {
        match self {
            Self::Speaker => mic::SPEAKER_RECORD_S,
            Self::Fork(_) => mic::FORK_RECORD_S,
        }
    }

    fn judge(self, sound: &[f32], fs: f64) -> Report {
        match self {
            Self::Speaker => Report::Speaker(mic::check_speaker(sound, fs)),
            Self::Fork(hz) => Report::Fork(mic::check_fork(sound, fs, hz)),
        }
    }
}

#[derive(Debug)]
pub enum Report {
    Speaker(SpeakerReport),
    Fork(ForkReport),
}

enum Command {
    Measure(Task),
    /// Nothing is measured until the test ends. `None` gives it up.
    Check(Option<Probe>),
}

/// Pictures. Dropped when the GUI cannot keep up.
#[derive(Debug)]
pub enum Row {
    Spectrum(SpectrumRow),
    Zoom(ZoomRow),
}

/// Readings. Never dropped. Each carries the key it was asked for, because the
/// GUI may have moved on in the meantime.
#[derive(Debug)]
pub enum Event {
    Onset,
    Live(KeyIndex, Result<Measurement, Rejection>),
    Settled {
        task: Task,
        result: Result<Measurement, Rejection>,
        audio: Vec<f32>,
    },
    Faded,
    /// How much of a test is recorded, from 0 to 1.
    Checking(f32),
    Checked(Report),
    /// The file has ended or the device is gone.
    End,
}

pub struct Engine {
    commands: Sender<Command>,
    pub rows: Receiver<Row>,
    pub events: Receiver<Event>,
}

impl Engine {
    /// `wake` is called whenever there is something new to draw.
    pub fn start(
        samples: Consumer<f32>,
        sample_rate: u32,
        a4_hz: f64,
        task: Task,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (commands, orders) = channel();
        let (row_tx, rows) = sync_channel(64);
        let (event_tx, events) = channel();
        let worker = Worker::new(f64::from(sample_rate), a4_hz, task, row_tx, event_tx);
        std::thread::spawn(move || worker.run(samples, &orders, &wake));
        Self { commands, rows, events }
    }

    pub fn set_task(&self, task: Task) {
        // Fails only after the input has ended, when there is nothing left to measure.
        let _ = self.commands.send(Command::Measure(task));
    }

    pub fn check(&self, probe: Option<Probe>) {
        let _ = self.commands.send(Command::Check(probe));
    }
}

struct Worker {
    fs: f64,
    task: Task,
    meter: Meter,
    spectrum: SpectrumRows,
    zoom: Zoom,
    /// Raw sound of the current strike with a short lead-in, for the archive.
    strike: Vec<f32>,
    in_strike: bool,
    /// A test of the microphone and what it has recorded so far.
    check: Option<(Probe, Vec<f32>)>,
    rows: SyncSender<Row>,
    events: Sender<Event>,
}

const LEAD_IN_S: f64 = 0.1;

impl Worker {
    fn new(fs: f64, a4_hz: f64, task: Task, rows: SyncSender<Row>, events: Sender<Event>) -> Self {
        Self {
            fs,
            task,
            meter: Meter::new(fs, task.request()),
            spectrum: SpectrumRows::new(fs, ROWS_PER_S, a4_hz),
            zoom: Zoom::new(fs, task.zoom_hz, ZOOM_ROWS_PER_S),
            strike: Vec::new(),
            in_strike: false,
            check: None,
            rows,
            events,
        }
    }

    fn run(mut self, mut samples: Consumer<f32>, commands: &Receiver<Command>, wake: &impl Fn()) {
        let hop = (self.fs / 100.0) as usize;
        let mut block = Vec::with_capacity(hop);
        loop {
            loop {
                match commands.try_recv() {
                    Ok(Command::Measure(task)) => self.set_task(task),
                    Ok(Command::Check(probe)) => {
                        self.check = probe.map(|p| (p, Vec::new()));
                        self.set_task(self.task);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            let ready = samples.slots();
            if ready < hop && !samples.is_abandoned() {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            if ready == 0 {
                self.finish();
                wake();
                return;
            }
            block.clear();
            if let Ok(chunk) = samples.read_chunk(ready.min(hop)) {
                block.extend(chunk);
            }
            self.feed(&block);
            wake();
        }
    }

    fn set_task(&mut self, task: Task) {
        if task.zoom_hz != self.task.zoom_hz {
            self.zoom = Zoom::new(self.fs, task.zoom_hz, ZOOM_ROWS_PER_S);
        }
        self.task = task;
        self.meter.set_request(task.request());
        self.in_strike = false;
    }

    fn feed(&mut self, block: &[f32]) {
        let rows = &self.rows;
        self.spectrum.push(block, |r| drop(rows.try_send(Row::Spectrum(r))));
        self.zoom.push(block, |r| drop(rows.try_send(Row::Zoom(r))));
        if let Some((probe, sound)) = &mut self.check {
            sound.extend_from_slice(block);
            let part = sound.len() as f64 / self.fs / probe.record_s();
            let _ = self.events.send(Event::Checking(part.min(1.0) as f32));
            if part >= 1.0 {
                self.judge(true);
            }
            return;
        }
        let mut found = Vec::new();
        self.meter.push(block, &mut found);
        for e in found {
            self.forward(e);
        }
        self.strike.extend_from_slice(block);
        let lead_in = (LEAD_IN_S * self.fs) as usize;
        if !self.in_strike && self.strike.len() > 2 * lead_in {
            self.strike.drain(..self.strike.len() - lead_in);
        }
    }

    fn forward(&mut self, event: MeterEvent) {
        let out = match event {
            MeterEvent::Onset => {
                let lead_in = (LEAD_IN_S * self.fs) as usize;
                self.strike.drain(..self.strike.len().saturating_sub(lead_in));
                self.in_strike = true;
                Event::Onset
            }
            MeterEvent::Live(r) => Event::Live(self.task.key, r),
            MeterEvent::Settled(result) => {
                self.in_strike = false;
                Event::Settled { task: self.task, result, audio: std::mem::take(&mut self.strike) }
            }
            MeterEvent::Faded => Event::Faded,
        };
        // The receiver goes away only when the window closes.
        let _ = self.events.send(out);
    }

    /// On a thread of its own, unless the sound has ended and nothing waits.
    fn judge(&mut self, aside: bool) {
        let Some((probe, sound)) = self.check.take() else { return };
        let (fs, events) = (self.fs, self.events.clone());
        let judge = move || drop(events.send(Event::Checked(probe.judge(&sound, fs))));
        if aside {
            std::thread::spawn(judge);
        } else {
            judge();
        }
    }

    fn finish(&mut self) {
        self.judge(false);
        let mut found = Vec::new();
        self.meter.flush(&mut found);
        for e in found {
            self.forward(e);
        }
        let _ = self.events.send(Event::End);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Source, open};

    /// Whole path with the virtual piano: thread, ring buffer, meter.
    #[test]
    fn virtual_piano_is_measured_and_archived() {
        let curve = TargetCurve::typical(440.0);
        let key = KeyIndex::A4;
        let (input, samples) = open(&Source::Synth, key, 440.0).unwrap();
        let task = Task { sounding: 1, ..Task::new(&curve, key, 1) };
        let synth = input.synth.clone().unwrap();
        crate::input::lock(&synth).play(key, [true, false, false]);
        let truth = crate::input::lock(&synth).piano.strings_hz(49)[0];
        let engine = Engine::start(samples, input.sample_rate, 440.0, task, || {});
        let (m, audio) = loop {
            match engine.events.recv_timeout(Duration::from_secs(20)).unwrap() {
                Event::Settled { result: Ok(m), audio, .. } => break (m, audio),
                _ => continue,
            }
        };
        assert!(muzykant_core::cents_between(m.f1_hz, truth).abs() < 0.2);
        assert!(engine.rows.try_iter().count() > 10);
        // The archived strike alone gives the same pitch.
        let mut meter = Meter::new(f64::from(input.sample_rate), task.request());
        let mut again = Vec::new();
        meter.push(&audio, &mut again);
        meter.flush(&mut again);
        let settled = again.iter().find_map(|e| match e {
            MeterEvent::Settled(Ok(m)) => Some(m.f1_hz),
            _ => None,
        });
        assert!(muzykant_core::cents_between(settled.unwrap(), truth).abs() < 0.2);
    }
}
