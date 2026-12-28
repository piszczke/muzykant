//! From a stream of samples to readings. Time is counted in samples, so the
//! result does not depend on how the stream was cut into blocks.

use crate::measure::{
    Analyzer, LONGEST_WINDOW_S, Measurement, Rejection, Request, chorus_window_s, fit_window_s,
    live_window_s,
};
use std::collections::VecDeque;

const HOP_S: f64 = 0.01;
/// The hammer blow: pitch is not defined yet.
pub(crate) const ATTACK_S: f64 = 0.1;
const LIVE_EVERY_S: f64 = 0.05;
/// A strike must beat the loudest of the last 100 ms by this much, so that
/// beating strings are not taken for new strikes.
const ONSET_RISE_DB: f64 = 4.0;
const ONSET_OVER_NOISE_DB: f64 = 9.0;
const QUIETEST_ONSET_DB: f64 = -65.0;
const FADE_OVER_NOISE_DB: f64 = 3.0;
const FADE_FROM_PEAK_DB: f64 = 45.0;

#[derive(Clone, Debug)]
pub enum MeterEvent {
    /// A key was struck.
    Onset,
    /// Latest window while the tone lasts. Follows the pin; for the needle only.
    Live(Result<Measurement, Rejection>),
    /// One per strike, from a fixed window after the attack. This one is worth storing.
    Settled(Result<Measurement, Rejection>),
    /// The tone is gone. Keep showing the last value as old, not as zero.
    Faded,
}

/// Second-order Butterworth high-pass at 20 Hz: removes DC and rumble.
struct HighPass {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl HighPass {
    fn new(fs: f64) -> Self {
        let w = std::f64::consts::TAU * 20.0 / fs;
        let (s, c) = w.sin_cos();
        let alpha = s / std::f64::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        let g = (1.0 + c) / 2.0 / a0;
        Self { b: [g, -2.0 * g, g], a: [-2.0 * c / a0, (1.0 - alpha) / a0], z: [0.0; 2] }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

struct Strike {
    /// Hops since the onset.
    age: usize,
    peak_db: f64,
    noise_db: f64,
    settled: bool,
    /// Sound was already there when listening began: a strike or just the room.
    from_start: bool,
    clipped: bool,
    /// Samples after the attack, newest last, limited to the longest window.
    tone: Vec<f32>,
}

/// Guided measurement of one key at a time.
pub struct Meter {
    fs: f64,
    hop: usize,
    analyzer: Analyzer,
    request: Request,
    filter: HighPass,
    pending: Vec<f32>,
    pending_clips: usize,
    /// Hop levels of the last three seconds, dBFS.
    levels: VecDeque<f64>,
    strike: Option<Strike>,
    /// Only look for strikes, measure nothing.
    onsets_only: bool,
}

impl Meter {
    pub fn new(sample_rate: f64, request: Request) -> Self {
        Self {
            fs: sample_rate,
            hop: ((HOP_S * sample_rate) as usize).max(1),
            analyzer: Analyzer::default(),
            request,
            filter: HighPass::new(sample_rate),
            pending: Vec::new(),
            pending_clips: 0,
            levels: VecDeque::new(),
            strike: None,
            onsets_only: false,
        }
    }

    pub fn request(&self) -> &Request {
        &self.request
    }

    /// Switches to another key or muting. The tone in progress belongs to the old one.
    pub fn set_request(&mut self, request: Request) {
        self.request = request;
        self.strike = None;
    }

    pub fn push(&mut self, block: &[f32], events: &mut Vec<MeterEvent>) {
        for &x in block {
            self.pending_clips += usize::from(x.abs() >= 0.999);
            let y = self.filter.run(f64::from(x)) as f32;
            self.pending.push(y);
            if self.pending.len() == self.hop {
                let hop = std::mem::take(&mut self.pending);
                self.on_hop(&hop, events);
                self.pending = hop;
                self.pending.clear();
                self.pending_clips = 0;
            }
        }
    }

    fn on_hop(&mut self, hop: &[f32], events: &mut Vec<MeterEvent>) {
        let power = hop.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / hop.len() as f64;
        let level = 10.0 * (power + 1e-12).log10();
        let recent = self.levels.iter().rev().take(10).copied().fold(-90.0, f64::max);
        // Quietest stretch of the last seconds, smoothed over 100 ms.
        let noise = self
            .levels
            .make_contiguous()
            .chunks(10)
            .map(|c| c.iter().sum::<f64>() / c.len() as f64)
            .reduce(f64::min)
            // A recording may start right on the strike.
            .unwrap_or(-90.0)
            .max(-90.0);
        self.levels.push_back(level);
        if self.levels.len() > (3.0 / HOP_S) as usize {
            self.levels.pop_front();
        }

        let in_attack = self.strike.as_ref().is_some_and(|s| (s.age as f64) * HOP_S < ATTACK_S);
        if !in_attack
            && level > QUIETEST_ONSET_DB
            && level > recent + ONSET_RISE_DB
            && level > noise + ONSET_OVER_NOISE_DB
        {
            self.finish(events);
            events.push(MeterEvent::Onset);
            self.strike = Some(Strike {
                age: 0,
                peak_db: level,
                noise_db: noise,
                settled: false,
                from_start: self.levels.len() == 1,
                clipped: self.pending_clips > 2,
                tone: Vec::with_capacity((LONGEST_WINDOW_S * self.fs) as usize + self.hop),
            });
            return;
        }

        let Some(strike) = &mut self.strike else {
            return;
        };
        strike.age += 1;
        strike.peak_db = strike.peak_db.max(level);
        strike.clipped |= !strike.settled && self.pending_clips > 2;
        if (strike.age as f64) * HOP_S <= ATTACK_S {
            return;
        }
        let max_len = (LONGEST_WINDOW_S * self.fs) as usize;
        if strike.settled && strike.tone.len() + hop.len() > max_len {
            strike.tone.drain(..hop.len());
        }
        strike.tone.extend_from_slice(hop);

        let smooth = self.levels.iter().rev().take(10).sum::<f64>() / 10.0;
        if smooth < strike.noise_db + FADE_OVER_NOISE_DB
            || smooth < strike.peak_db - FADE_FROM_PEAK_DB
        {
            self.finish(events);
            events.push(MeterEvent::Faded);
            self.strike = None;
            return;
        }

        if self.onsets_only {
            strike.settled = true;
            return;
        }
        let fit_len = (fit_window_s(self.request.key) * self.fs) as usize;
        let settle_len = if self.request.sounding > 1 {
            (chorus_window_s(self.request.key) * self.fs) as usize
        } else {
            fit_len
        };
        if !strike.settled && strike.tone.len() >= settle_len {
            self.settle(events);
        } else if strike.age.is_multiple_of((LIVE_EVERY_S / HOP_S) as usize) {
            let live_len = (live_window_s(self.request.key) * self.fs) as usize;
            let from = strike.tone.len().saturating_sub(live_len);
            let live = Request { sounding: 1, ..self.request };
            let r = self.analyzer.measure(&strike.tone[from..], self.fs, &live);
            if r != Err(Rejection::TooShort) {
                events.push(MeterEvent::Live(r));
            }
        }
    }

    fn settle(&mut self, events: &mut Vec<MeterEvent>) {
        let Some(strike) = &mut self.strike else {
            return;
        };
        strike.settled = true;
        if self.onsets_only {
            return;
        }
        let r = if strike.clipped {
            Err(Rejection::Clipped)
        } else {
            self.analyzer.measure(&strike.tone, self.fs, &self.request)
        };
        // Room noise at switch-on is not a failed strike.
        if !(strike.from_start && r == Err(Rejection::NoTone)) {
            events.push(MeterEvent::Settled(r));
        }
    }

    /// The tone ended early (new strike, damper): use what there is.
    fn finish(&mut self, events: &mut Vec<MeterEvent>) {
        if self.strike.as_ref().is_some_and(|s| !s.settled) {
            self.settle(events);
        }
    }

    /// End of a recording: reports a strike that had no time to settle.
    pub fn flush(&mut self, events: &mut Vec<MeterEvent>) {
        self.finish(events);
        self.strike = None;
    }
}

/// The filter every measurement sees, for a whole recording at once.
pub(crate) fn high_pass(samples: &[f32], sample_rate: f64) -> Vec<f32> {
    let mut filter = HighPass::new(sample_rate);
    samples.iter().map(|x| filter.run(f64::from(*x)) as f32).collect()
}

/// First sample of every strike in a recording.
pub(crate) fn find_strikes(samples: &[f32], sample_rate: f64) -> Vec<usize> {
    // The key does not matter: nothing is measured.
    let mut meter = Meter::new(sample_rate, Request::new(crate::KeyIndex::A4, 440.0, 1));
    meter.onsets_only = true;
    let mut starts = Vec::new();
    let mut events = Vec::new();
    for (i, block) in samples.chunks(meter.hop).enumerate() {
        meter.push(block, &mut events);
        if events.drain(..).any(|e| matches!(e, MeterEvent::Onset)) {
            starts.push(i * meter.hop);
        }
    }
    starts
}
