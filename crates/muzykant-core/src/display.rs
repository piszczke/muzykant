//! Pictures of sound for the GUI, which itself computes nothing.

use crate::{KeyIndex, heard::Listener};
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};
use std::{collections::VecDeque, f64::consts::TAU, sync::Arc};

pub const COLUMNS_PER_KEY: usize = 12;
/// Waterfall columns: the fundamental of a key falls in the middle of that key.
pub const COLUMNS: usize = KeyIndex::COUNT * COLUMNS_PER_KEY;
pub const ZOOM_CENTS: usize = 50;
/// Zoom columns, one per cent, zero in the middle.
pub const ZOOM_COLUMNS: usize = 2 * ZOOM_CENTS + 1;

const WINDOW: usize = 16_384;
/// Zero-padded, because in the lowest octave a plain bin is wider than a key.
const NFFT: usize = 4 * WINDOW;
/// Height of the picture: level 0 is this far below level 1.
pub const RANGE_DB: f32 = 65.0;

/// Frequency at a place on the column axis of the spectrum.
pub fn column_hz(column: f64, a4_hz: f64) -> f64 {
    let semitones = column / COLUMNS_PER_KEY as f64 - 0.5;
    KeyIndex::FIRST.equal_tempered_hz(a4_hz) * (semitones / 12.0).exp2()
}

/// Inverse of [`column_hz`].
pub fn hz_column(hz: f64, a4_hz: f64) -> f64 {
    let semitones = 12.0 * (hz / KeyIndex::FIRST.equal_tempered_hz(a4_hz)).log2();
    (semitones + 0.5) * COLUMNS_PER_KEY as f64
}

/// The same frequencies as the keys: sound falls onto its key.
#[derive(Clone, Debug)]
pub struct SpectrumRow {
    /// Level 0–1 for every column.
    pub levels: Vec<f32>,
    /// What level 1 stands for. A full-scale sine is 0 dBFS.
    pub top_db: f32,
    /// Rough guess of the key that is sounding.
    pub heard: Option<KeyIndex>,
}

/// Spectrum rows, one per `1/rows_per_s`.
pub struct SpectrumRows {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    ring: VecDeque<f32>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    /// Bin position of every column boundary.
    edges: Vec<f32>,
    hop: usize,
    waiting: usize,
    top_db: f32,
    listener: Listener,
    /// Listening is slower than drawing and needs no more than every third row.
    until_listening: u32,
    heard: Option<KeyIndex>,
}

impl SpectrumRows {
    pub fn new(sample_rate: f64, rows_per_s: f64, a4_hz: f64) -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(NFFT);
        let edges = (0..=COLUMNS)
            .map(|c| (column_hz(c as f64, a4_hz) * NFFT as f64 / sample_rate) as f32)
            .collect();
        Self {
            window: (0..WINDOW)
                .map(|i| (0.5 - 0.5 * (TAU * i as f64 / WINDOW as f64).cos()) as f32)
                .collect(),
            ring: VecDeque::from(vec![0.0; WINDOW]),
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            edges,
            hop: ((sample_rate / rows_per_s) as usize).max(1),
            waiting: 0,
            top_db: -40.0,
            listener: Listener::new(sample_rate / NFFT as f64, a4_hz),
            until_listening: 0,
            heard: None,
        }
    }

    pub fn push(&mut self, block: &[f32], mut row: impl FnMut(SpectrumRow)) {
        for &x in block {
            self.ring.pop_front();
            self.ring.push_back(x);
            self.waiting += 1;
            if self.waiting == self.hop {
                self.waiting = 0;
                if let Some(r) = self.compute() {
                    row(r);
                }
            }
        }
    }

    fn compute(&mut self) -> Option<SpectrumRow> {
        for ((o, x), w) in self.input.iter_mut().zip(&self.ring).zip(&self.window) {
            *o = x * w;
        }
        self.input[WINDOW..].fill(0.0);
        self.fft.process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch).ok()?;
        let last = self.output.len() - 2;
        let mag = |i: usize| self.output[i.min(last)].norm() * 4.0 / WINDOW as f32;
        let db: Vec<f32> = self
            .edges
            .windows(2)
            .map(|e| {
                let m = if e[1] - e[0] < 1.5 {
                    let x = 0.5 * (e[0] + e[1]);
                    let i = x as usize;
                    let t = x - i as f32;
                    mag(i) * (1.0 - t) + mag(i + 1) * t
                } else {
                    (e[0].ceil() as usize..=e[1] as usize).map(mag).fold(0.0, f32::max)
                };
                20.0 * (m + 1e-7).log10()
            })
            .collect();
        // Slow automatic gain, so quiet microphones still give a picture.
        let peak = db.iter().copied().fold(-70.0, f32::max);
        self.top_db = peak.max(self.top_db - 0.05);
        let bottom = self.top_db - RANGE_DB;
        let levels = db.into_iter().map(|v| ((v - bottom) / RANGE_DB).clamp(0.0, 1.0)).collect();
        if self.until_listening == 0 {
            self.until_listening = 3;
            let all: Vec<f32> = (0..=last).map(|i| 20.0 * (mag(i) + 1e-7).log10()).collect();
            self.heard = self.listener.hear(&all);
        }
        self.until_listening -= 1;
        Some(SpectrumRow { levels, top_db: self.top_db, heard: self.heard })
    }
}

#[derive(Clone, Debug)]
pub struct ZoomRow {
    /// Level 0–1 for −50…+50 cents around the target.
    pub levels: Vec<f32>,
    /// Phase against the target, in turns. Rising means sharp. For the strobe.
    pub phase: f32,
}

/// Narrow band around one partial: heterodyne, decimation, short DFT.
pub struct Zoom {
    step: Complex<f64>,
    osc: Complex<f64>,
    /// Three cascaded boxcars before decimation.
    stages: [Boxcar; 3],
    decimation: usize,
    count: usize,
    band: VecDeque<Complex<f64>>,
    /// One DFT kernel (window included) per column.
    kernels: Vec<Vec<Complex<f64>>>,
    rows_every: usize,
    since_row: usize,
}

struct Boxcar {
    ring: Vec<Complex<f64>>,
    at: usize,
    sum: Complex<f64>,
}

impl Boxcar {
    fn new(len: usize) -> Self {
        Self { ring: vec![Complex::default(); len], at: 0, sum: Complex::default() }
    }

    fn run(&mut self, x: Complex<f64>) -> Complex<f64> {
        self.sum += x - self.ring[self.at];
        self.ring[self.at] = x;
        self.at += 1;
        if self.at == self.ring.len() {
            self.at = 0;
            // Start each lap from the exact sum, or rounding errors pile up.
            self.sum = self.ring.iter().sum();
        }
        self.sum / self.ring.len() as f64
    }
}

impl Zoom {
    const WINDOW_S: f64 = 1.0;

    pub fn new(sample_rate: f64, target_hz: f64, rows_per_s: f64) -> Self {
        let edge = target_hz * ((ZOOM_CENTS as f64 / 1200.0).exp2() - 1.0);
        let rate = (edge * 5.0).clamp(150.0, 1500.0);
        let decimation = ((sample_rate / rate) as usize).max(1);
        let rate = sample_rate / decimation as f64;
        let len = (rate * Self::WINDOW_S) as usize;
        let kernels = (0..ZOOM_COLUMNS)
            .map(|c| {
                let cents = c as f64 - ZOOM_CENTS as f64;
                let f = target_hz * ((cents / 1200.0).exp2() - 1.0);
                (0..len)
                    .map(|i| {
                        let w = (0.5 - 0.5 * (TAU * i as f64 / len as f64).cos()) * 2.0;
                        Complex::from_polar(w / len as f64, -TAU * f * i as f64 / rate)
                    })
                    .collect()
            })
            .collect();
        Self {
            step: Complex::from_polar(1.0, -TAU * target_hz / sample_rate),
            osc: Complex::new(1.0, 0.0),
            stages: std::array::from_fn(|_| Boxcar::new(decimation)),
            decimation,
            count: 0,
            band: VecDeque::from(vec![Complex::default(); len]),
            kernels,
            rows_every: ((rate / rows_per_s) as usize).max(1),
            since_row: 0,
        }
    }

    pub fn push(&mut self, block: &[f32], mut row: impl FnMut(ZoomRow)) {
        for &x in block {
            let mut z = self.osc * f64::from(x) * 2.0;
            self.osc *= self.step;
            for s in &mut self.stages {
                z = s.run(z);
            }
            self.count += 1;
            if self.count < self.decimation {
                continue;
            }
            self.count = 0;
            self.osc /= self.osc.norm();
            self.band.pop_front();
            self.band.push_back(z);
            self.since_row += 1;
            if self.since_row >= self.rows_every {
                self.since_row = 0;
                row(self.compute(z));
            }
        }
    }

    fn compute(&self, now: Complex<f64>) -> ZoomRow {
        let mags: Vec<f64> = self
            .kernels
            .iter()
            .map(|k| k.iter().zip(&self.band).map(|(a, b)| a * b).sum::<Complex<f64>>().norm())
            .collect();
        // Absolute floor of -80 dBFS keeps silence dark.
        let top = mags.iter().copied().fold(1e-4, f64::max);
        let level = |m: f64| (1.0 + (m / top).max(1e-9).log10() * 20.0 / 40.0).clamp(0.0, 1.0);
        let gain = ((top / 1e-4).log10() / 1.5).clamp(0.0, 1.0);
        ZoomRow {
            levels: mags.into_iter().map(|m| (level(m) * gain) as f32).collect(),
            phase: (now.arg() / TAU) as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shift_cents;

    const FS: f64 = 48e3;

    fn sine(hz: f64, seconds: f64) -> Vec<f32> {
        (0..(seconds * FS) as usize)
            .map(|i| (0.1 * (TAU * hz * i as f64 / FS).sin()) as f32)
            .collect()
    }

    fn loudest(levels: &[f32]) -> usize {
        (0..levels.len()).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap()
    }

    #[test]
    fn every_fundamental_falls_on_its_own_key() {
        for key in KeyIndex::all() {
            let mut last = Vec::new();
            let mut rows = SpectrumRows::new(FS, 60.0, 440.0);
            rows.push(&sine(key.equal_tempered_hz(440.0), 0.4), |r| last = r.levels);
            assert_eq!(last.len(), COLUMNS);
            assert_eq!(loudest(&last) / COLUMNS_PER_KEY, key.slot(), "{key:?}");
        }
    }

    #[test]
    fn scale_is_in_dbfs_and_the_axis_goes_both_ways() {
        let mut last = None;
        // Amplitude 0.1 is -20 dBFS.
        SpectrumRows::new(FS, 60.0, 440.0).push(&sine(440.0, 0.5), |r| last = Some(r));
        assert!((last.unwrap().top_db + 20.0).abs() < 0.5);
        for hz in [30.0, 440.0, 4000.0] {
            assert!((column_hz(hz_column(hz, 442.0), 442.0) - hz).abs() < 1e-9);
        }
    }

    #[test]
    fn zoom_shows_the_offset_in_cents() {
        for (hz, cents) in [(110.0, -20.0), (880.0, 7.0), (4186.0, 45.0)] {
            let mut last = None;
            Zoom::new(FS, hz, 30.0).push(&sine(shift_cents(hz, cents), 1.5), |r| last = Some(r));
            let got = loudest(&last.unwrap().levels) as f64 - ZOOM_CENTS as f64;
            assert!((got - cents).abs() <= 1.0, "{hz}: {got} instead of {cents}");
        }
    }

    #[test]
    fn strobe_turns_at_the_difference_frequency() {
        let mut phases = Vec::new();
        Zoom::new(FS, 440.0, 30.0).push(&sine(440.5, 3.0), |r| phases.push(r.phase));
        let turned: f32 =
            phases[30..].windows(2).map(|w| (w[1] - w[0] + 0.5).rem_euclid(1.0) - 0.5).sum();
        let seconds = (phases.len() - 31) as f32 / 30.0;
        assert!((turned / seconds - 0.5).abs() < 0.05, "{} Hz", turned / seconds);
    }

    #[test]
    fn silence_is_dark() {
        let mut last = None;
        Zoom::new(FS, 440.0, 30.0).push(&[0.0; 96_000], |r| last = Some(r));
        assert!(last.unwrap().levels.iter().all(|l| *l == 0.0));
    }
}
