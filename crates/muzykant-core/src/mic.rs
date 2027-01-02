//! Is the microphone fit for tuning? Two tests that complete each other.
//!
//! The speaker plays a known sequence, which shows the band, the noise and what happens to
//! a loud, a quiet and a long tone. It cannot prove the pitch, because the speaker and the
//! microphone of one computer share a clock, and echo cancelling may remove the sound.
//! A tuning fork depends on neither, but it has a single tone.

use serde::Serialize;
use std::f64::consts::TAU;

/// Tones of the speaker test. The piano needs them all but the lowest, which small
/// speakers cannot play.
pub const SCALE_HZ: [f64; 7] = [110.0, 220.0, 440.0, 880.0, 1760.0, 3520.0, 7040.0];

const QUIET_S: f64 = 1.5;
const SCALE_LEN_S: f64 = 0.4;
const SCALE_STEP_S: f64 = 0.5;
/// A loud second and a quiet one, one right after the other.
const STEP_AT_S: f64 = 5.2;
const STEP_HZ: f64 = 880.0;
const STEP_DB: f64 = -20.0;
/// Long enough for noise reduction to take the tone for a fan.
const LONG_AT_S: f64 = 7.5;
const LONG_S: f64 = 5.0;
const LONG_HZ: f64 = 660.0;
pub const SPEAKER_S: f64 = LONG_AT_S + LONG_S;
/// The sound may come this late.
const LATEST_S: f64 = 2.0;
/// How long to record while the speaker plays.
pub const SPEAKER_RECORD_S: f64 = SPEAKER_S + LATEST_S + 0.3;
/// How long to record for the fork, with the time to strike it.
pub const FORK_RECORD_S: f64 = 15.0;

/// Above the noise, for a tone to count as heard.
const HEARD_DB: f64 = 12.0;
/// A step or a long tone may be off by this much because of the room.
const LEVEL_TOLERANCE_DB: f64 = 3.0;
/// A warm or a cheap fork is off by a cent or two.
const PITCH_TOLERANCE_CENTS: f64 = 4.0;
/// A fork further away than this is a different fork.
const FORK_RANGE_CENTS: f64 = 120.0;
const FORK_MIN_S: f64 = 3.0;
const FLOOR_DB: f64 = -160.0;

/// What is wrong, or may be.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// Only zeros: muted, or the system does not let the app listen.
    Silent,
    /// The test tone was not found.
    NotHeard,
    Clipped,
    /// The silence is made of zeros although the microphone hears: a noise gate.
    Gated,
    /// Nothing above this frequency, as in a phone call.
    NarrowBand(f64),
    /// A long tone changed its level: noise reduction or automatic gain.
    LongTone(f64),
    /// Twenty decibels came out as this many.
    Step(f64),
    /// Cents away from what was played.
    Pitch(f64),
    /// The fork was not heard for long enough, or it was moved.
    Unsteady,
    /// A fork can only get quieter, this one did not.
    NotFading,
    /// The fork faded faster and faster, by this many decibels at the end.
    CutOff(f64),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SpeakerReport {
    /// Level of the silence before the sound, in dBFS.
    pub noise_db: f64,
    /// Each tone of the scale above the noise, `None` when it was not heard.
    pub scale_db: [Option<f64>; SCALE_HZ.len()],
    /// The loud tone minus the quiet one; 20 in an honest microphone.
    pub step_db: Option<f64>,
    /// Change of the long tone between its beginning and its end.
    pub long_db: Option<f64>,
    pub cents: Option<f64>,
    pub faults: Vec<Fault>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ForkReport {
    pub hz: Option<f64>,
    pub cents: Option<f64>,
    /// How fast it faded.
    pub fade_db_per_s: Option<f64>,
    pub faults: Vec<Fault>,
}

/// Both tests together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fitness {
    Good,
    /// The fork was clean, so what the speaker test found is rather the speaker, the room or
    /// echo cancelling, which a piano does not meet.
    SpeakerInDoubt,
    Bad,
    /// This test is still missing, or has to be repeated.
    NeedsSpeaker,
    NeedsFork,
}

pub fn fitness(speaker: Option<&SpeakerReport>, fork: Option<&ForkReport>) -> Fitness {
    let of_speaker = speaker.map_or(&[][..], |r| &r.faults);
    let of_fork = fork.map_or(&[][..], |r| &r.faults);
    let proven = of_speaker.iter().any(|f| {
        matches!(f, Fault::Silent | Fault::Gated | Fault::NarrowBand(_) | Fault::Pitch(_))
    });
    let again = |f: &Fault| matches!(f, Fault::NotHeard | Fault::Unsteady | Fault::Clipped);
    if proven || !of_fork.iter().all(again) {
        Fitness::Bad
    } else if fork.is_none() || !of_fork.is_empty() {
        Fitness::NeedsFork
    } else if speaker.is_none() {
        Fitness::NeedsSpeaker
    } else if of_speaker.is_empty() {
        Fitness::Good
    } else {
        Fitness::SpeakerInDoubt
    }
}

/// The sequence for the speaker.
pub fn speaker_signal(fs: f64) -> Vec<f32> {
    let mut out = vec![0.0f32; (SPEAKER_S * fs) as usize];
    let mut add = |at_s: f64, len_s: f64, hz: f64, gain: f64| {
        let from = (at_s * fs) as usize;
        for (i, x) in out.iter_mut().skip(from).take((len_s * fs) as usize).enumerate() {
            let s = i as f64 / fs;
            let edge = (s.min(len_s - s) / 0.01).clamp(0.0, 1.0);
            *x += (gain * edge * (TAU * hz * s).sin()) as f32;
        }
    };
    for (i, hz) in SCALE_HZ.iter().enumerate().filter(|(_, hz)| **hz < fs * 0.45) {
        add(QUIET_S + i as f64 * SCALE_STEP_S, SCALE_LEN_S, *hz, 0.25);
    }
    add(STEP_AT_S, 1.0, STEP_HZ, 0.25);
    add(STEP_AT_S + 1.0, 1.0, STEP_HZ, 0.25 * 10f64.powf(STEP_DB / 20.0));
    add(LONG_AT_S, LONG_S, LONG_HZ, 0.15);
    out
}

fn db(amplitude: f64) -> f64 {
    (20.0 * amplitude.max(1e-12).log10()).max(FLOOR_DB)
}

/// Amplitude and phase of one frequency under a Hann window; the phase is that of a clock
/// which started with the recording.
fn tone(x: &[f32], from: usize, len: usize, hz: f64, fs: f64) -> (f64, f64) {
    let Some(x) = x.get(from..from + len).filter(|x| !x.is_empty()) else { return (0.0, 0.0) };
    let turn = |turns: f64| (TAU * turns.fract()).sin_cos();
    let ((step_im, step_re), (mut im, mut re)) = (turn(hz / fs), turn(hz * from as f64 / fs));
    let ((w_im, w_re), (mut v_im, mut v_re)) = (turn(1.0 / len as f64), (0.0f64, 1.0f64));
    let (mut a, mut b) = (0.0, 0.0);
    for s in x {
        let s = f64::from(*s) * (1.0 - v_re);
        a += s * re;
        b -= s * im;
        (re, im) = (re * step_re - im * step_im, re * step_im + im * step_re);
        (v_re, v_im) = (v_re * w_re - v_im * w_im, v_re * w_im + v_im * w_re);
    }
    (2.0 * a.hypot(b) / len as f64, b.atan2(a))
}

/// A recording addressed in seconds.
struct Sound<'a> {
    x: &'a [f32],
    fs: f64,
}

impl Sound<'_> {
    fn at(&self, s: f64) -> usize {
        (s.max(0.0) * self.fs) as usize
    }

    fn seconds(&self) -> f64 {
        self.x.len() as f64 / self.fs
    }

    fn level(&self, from_s: f64, len_s: f64, hz: f64) -> f64 {
        tone(self.x, self.at(from_s), self.at(len_s), hz, self.fs).0
    }

    fn part(&self, from_s: f64, to_s: f64) -> &[f32] {
        let to = self.at(to_s).min(self.x.len());
        &self.x[self.at(from_s).min(to)..to]
    }

    /// Exact frequency of a steady tone close to `hz`, from how its phase drifts.
    fn pitch(&self, from_s: f64, to_s: f64, hz: f64) -> Option<f64> {
        const WINDOW_S: f64 = 0.2;
        const HOP_S: f64 = 0.05;
        let count = ((to_s - from_s - WINDOW_S) / HOP_S) as usize;
        if count < 10 {
            return None;
        }
        let (mut phase, mut last) = (0.0, None);
        let points: Vec<(f64, f64, f64)> = (0..count)
            .map(|i| {
                let from = self.at(from_s + i as f64 * HOP_S);
                let (amplitude, now) = tone(self.x, from, self.at(WINDOW_S), hz, self.fs);
                let drift = now - last.unwrap_or(now);
                phase += drift - TAU * (drift / TAU).round();
                last = Some(now);
                (from as f64 / self.fs, phase, amplitude * amplitude)
            })
            .collect();
        Some(hz + slope(&points)? / TAU)
    }

    /// The strongest of the frequencies around `hz`, in steps fine enough for [`Self::pitch`].
    fn near(&self, from_s: f64, hz: f64, cents: f64) -> (f64, f64) {
        let width = hz * ((cents / 1200.0).exp2() - 1.0);
        let steps = (width / 1.0).ceil() as i32;
        (-steps..=steps)
            .map(|i| hz + f64::from(i) * width / f64::from(steps))
            .map(|f| (self.level(from_s, 0.5, f), f))
            .fold((0.0, hz), |best, x| if x.0 > best.0 { x } else { best })
    }

    fn is_silent(&self) -> bool {
        self.x.iter().all(|x| x.abs() < 1e-5)
    }

    fn is_clipped(&self) -> bool {
        self.x.iter().filter(|x| x.abs() > 0.99).count() > 3
    }
}

/// Slope of a line through (x, y, weight).
fn slope(points: &[(f64, f64, f64)]) -> Option<f64> {
    let sum = |f: &dyn Fn(&(f64, f64, f64)) -> f64| points.iter().map(f).sum::<f64>();
    let w = sum(&|p| p.2);
    let (mx, my) = (sum(&|p| p.0 * p.2) / w, sum(&|p| p.1 * p.2) / w);
    let value = sum(&|p| p.2 * (p.0 - mx) * (p.1 - my)) / sum(&|p| p.2 * (p.0 - mx).powi(2));
    value.is_finite().then_some(value)
}

fn cents(hz: f64, of: f64) -> f64 {
    1200.0 * (hz / of).log2()
}

/// How late the sequence came, from the rhythm of the scale.
fn lag(sound: &Sound) -> f64 {
    const HOP_S: f64 = 0.02;
    const WINDOW_S: f64 = 0.08;
    let end_s = QUIET_S + SCALE_HZ.len() as f64 * SCALE_STEP_S + LATEST_S;
    let frames = (end_s.min(sound.seconds()) / HOP_S) as usize;
    let tracks: Vec<Vec<f64>> = SCALE_HZ
        .iter()
        .map(|hz| {
            let track: Vec<f64> =
                (0..frames).map(|i| sound.level(i as f64 * HOP_S, WINDOW_S, *hz)).collect();
            let top = track.iter().copied().fold(1e-12, f64::max);
            track.into_iter().map(|a| a / top).collect()
        })
        .collect();
    let score = |lag: usize| -> f64 {
        let each = |(i, track): (usize, &Vec<f64>)| {
            let start = lag + ((QUIET_S + i as f64 * SCALE_STEP_S) / HOP_S) as usize;
            let len = ((SCALE_LEN_S - WINDOW_S) / HOP_S) as usize;
            let inside: f64 = track.iter().skip(start).take(len).sum::<f64>() / len as f64;
            inside - track.iter().sum::<f64>() / track.len().max(1) as f64
        };
        tracks.iter().enumerate().map(each).sum()
    };
    let best = (0..(LATEST_S / HOP_S) as usize)
        .map(|l| (score(l), l))
        .fold((f64::MIN, 0), |best, x| if x.0 > best.0 { x } else { best });
    best.1 as f64 * HOP_S
}

/// What came back while [`speaker_signal`] was being played.
pub fn check_speaker(x: &[f32], fs: f64) -> SpeakerReport {
    let sound = Sound { x, fs };
    let lag = lag(&sound);
    let silence = sound.part(0.3, lag + QUIET_S - 0.1);
    let power: f64 = silence.iter().map(|x| f64::from(*x).powi(2)).sum();
    let noise_db = db((power / silence.len().max(1) as f64).sqrt());
    let mut report = SpeakerReport {
        noise_db,
        scale_db: [None; SCALE_HZ.len()],
        step_db: None,
        long_db: None,
        cents: None,
        faults: Vec::new(),
    };
    if sound.is_silent() {
        report.faults.push(Fault::Silent);
        return report;
    }
    // Noise at the same frequency, measured in the same way.
    let noise_at = |hz: f64, len_s: f64| {
        let end = lag + QUIET_S - 0.1 - len_s;
        let levels = [0.3, (0.3 + end) / 2.0, end].map(|s| sound.level(s, len_s, hz));
        db(levels.into_iter().fold(0.0, f64::max)).max(-120.0)
    };
    for (i, hz) in SCALE_HZ.iter().enumerate() {
        let from = lag + QUIET_S + i as f64 * SCALE_STEP_S + 0.05;
        let above = db(sound.level(from, 0.3, *hz)) - noise_at(*hz, 0.3);
        report.scale_db[i] = (above > HEARD_DB).then_some(above);
    }
    if sound.is_clipped() {
        report.faults.push(Fault::Clipped);
    }
    // One tone may be an accident of the room.
    if report.scale_db.iter().flatten().count() < 2 {
        report.faults.push(Fault::NotHeard);
        return report;
    }
    let zeros = silence.iter().filter(|x| **x == 0.0).count();
    if zeros * 2 > silence.len() {
        report.faults.push(Fault::Gated);
    }
    let highest = report.scale_db.iter().rposition(Option::is_some).map_or(0.0, |i| SCALE_HZ[i]);
    if highest < 3000.0 || fs < 32_000.0 {
        report.faults.push(Fault::NarrowBand(highest));
    }

    // The ends of both halves, when automatic gain has had time to react.
    let level = |from: f64, hz: f64| db(sound.level(lag + from, 0.4, hz));
    let (loud, soft) = (level(STEP_AT_S + 0.5, STEP_HZ), level(STEP_AT_S + 1.5, STEP_HZ));
    let noise = noise_at(STEP_HZ, 0.4);
    if loud - noise > HEARD_DB - STEP_DB {
        let step = loud - soft.max(noise);
        report.step_db = Some(step);
        if (step + STEP_DB).abs() > LEVEL_TOLERANCE_DB {
            report.faults.push(Fault::Step(step));
        }
    }
    let noise = noise_at(LONG_HZ, 0.4);
    let (first, last) = (level(LONG_AT_S + 0.1, LONG_HZ), level(LONG_AT_S + LONG_S - 0.6, LONG_HZ));
    if first - noise > HEARD_DB {
        let change = last.max(noise) - first;
        report.long_db = Some(change);
        if change.abs() > LEVEL_TOLERANCE_DB {
            report.faults.push(Fault::LongTone(change));
        }
        let (from, to) = (lag + LONG_AT_S + 0.1, lag + LONG_AT_S + LONG_S - 0.1);
        report.cents = sound.pitch(from, to, LONG_HZ).map(|hz| cents(hz, LONG_HZ));
    }
    if let Some(c) = report.cents.filter(|c| c.abs() > 1.0) {
        report.faults.push(Fault::Pitch(c));
    }
    report
}

/// A recording of a tuning fork struck somewhere near its beginning.
pub fn check_fork(x: &[f32], fs: f64, fork_hz: f64) -> ForkReport {
    const HOP_S: f64 = 0.25;
    let sound = Sound { x, fs };
    let mut report = ForkReport { hz: None, cents: None, fade_db_per_s: None, faults: Vec::new() };
    if sound.is_silent() {
        report.faults.push(Fault::Silent);
        return report;
    }
    if sound.is_clipped() {
        report.faults.push(Fault::Clipped);
    }
    let windows = (sound.seconds() / HOP_S) as usize;
    let (mut top, mut hz, mut at) = (0.0, fork_hz, 0.0);
    for i in 0..windows {
        let from = i as f64 * HOP_S;
        let (level, f) = sound.near(from, fork_hz, FORK_RANGE_CENTS);
        if level > top {
            (top, hz, at) = (level, f, from);
        }
    }
    // What a tone that is not there looks like: just outside the range of any fork.
    let beside = [0.85, 0.89, 1.12, 1.17].map(|k| sound.level(at, 0.5, fork_hz * k));
    let noise = beside.iter().sum::<f64>() / beside.len() as f64;
    if db(top) - db(noise) < HEARD_DB + 6.0 {
        report.faults.push(Fault::NotHeard);
        return report;
    }

    // The strike itself and the hand that puts the fork down are left out.
    let start = at + 0.5;
    let floor = db(noise).max(db(top) - 40.0) + HEARD_DB;
    let track: Vec<(f64, f64, f64)> = (0..)
        .map(|i| start + f64::from(i) * 0.1)
        .take_while(|s| s + 0.2 < sound.seconds())
        .map(|s| (s, db(sound.level(s, 0.2, hz)), 1.0))
        .take_while(|p| p.1 > floor)
        .collect();
    let Some(end) = track.last().map(|p| p.0).filter(|end| end - start >= FORK_MIN_S) else {
        // The end came too soon. A hand or noise reduction, and this alone cannot tell.
        report.faults.push(Fault::Unsteady);
        return report;
    };
    report.hz = sound.pitch(start, end, hz);
    report.cents = report.hz.map(|f| cents(f, fork_hz));
    if let Some(c) = report.cents.filter(|c| c.abs() > PITCH_TOLERANCE_CENTS) {
        report.faults.push(Fault::Pitch(c));
    }

    let (early, late) = track.split_at(track.len() / 2);
    let (whole, first, second) = (slope(&track), slope(early), slope(late));
    report.fade_db_per_s = whole.map(|s| -s);
    if let (Some(whole), Some(first), Some(second)) = (whole, first, second) {
        // How far below the line of the first half the second one ended.
        let bend = (first - second) * (end - start) / 2.0;
        let step = track.windows(3).map(|w| (w[2].1 - w[0].1).abs()).fold(0.0, f64::max);
        if whole.max(first) > -0.15 {
            report.faults.push(Fault::NotFading);
        } else if step > 6.0 {
            report.faults.push(Fault::Unsteady);
        } else if bend > 2.0 * LEVEL_TOLERANCE_DB {
            report.faults.push(Fault::CutOff(bend));
        }
    }
    report
}
