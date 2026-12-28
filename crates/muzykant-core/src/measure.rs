//! Pitch of a known key: coarse (offset x B) grid, peak interpolation, robust fit.

use crate::{
    DSP_VERSION, KeyIndex, cents_between,
    inharmonicity::{Fit, Point, fit, fit_known_b, partial_from_first, partial_hz, typical_b},
    shift_cents,
    spectrum::Spectrum,
};
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};

/// Search range around the expected pitch.
pub const SEARCH_CENTS: f64 = 200.0;
/// Readings below this confidence are rejected, so they can never reach the database.
pub const MIN_CONFIDENCE: f64 = 0.5;
/// Longest window any key uses.
pub const LONGEST_WINDOW_S: f64 = 2.0;

const COARSE_WINDOW_S: f64 = 0.3;
const MIN_WINDOW_S: f64 = 0.25;
const MAX_PARTIAL_HZ: f64 = 12_000.0;
/// ln(4) = 12 dB over the floor: rarely reached by noise alone.
const PARTIAL_LN_SNR: f64 = 1.386;

const COARSE_RANGE_NEPERS: f64 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct Request {
    pub key: KeyIndex,
    /// Where the first partial is expected; the search covers ±200 cents around it.
    pub expected_hz: f64,
    /// How many strings are free to sound (the rest is muted).
    pub sounding: u8,
    /// B from an earlier run. Give it while tuning; leave it out to measure B.
    pub known_b: Option<f64>,
}

impl Request {
    /// Starts at equal temperament, which is close enough for searching.
    pub fn new(key: KeyIndex, a4_hz: f64, sounding: u8) -> Self {
        Self { key, expected_hz: key.equal_tempered_hz(a4_hz), sounding, known_b: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Partial {
    pub n: u32,
    pub hz: f64,
    pub snr_db: f64,
}

/// What the spectrum says about the strings of one key. It never says *which* string is which.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chorus {
    pub sounding: u8,
    /// First partials of the pitches that could be told apart, lowest first.
    /// Empty when only one pitch is visible.
    pub pitches_hz: Vec<f64>,
    /// Strings closer than this may look like one.
    pub resolution_cents: f64,
}

impl Chorus {
    pub fn is_resolved(&self) -> bool {
        self.sounding == 1 || self.pitches_hz.len() == usize::from(self.sounding)
    }

    /// Highest minus lowest visible pitch; `None` when strings could not be told apart.
    pub fn spread_cents(&self) -> Option<f64> {
        match (self.pitches_hz.first(), self.pitches_hz.last()) {
            (Some(lo), Some(hi)) => Some(cents_between(*hi, *lo)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    pub key: KeyIndex,
    /// First partial; the median string when the strings are apart.
    pub f1_hz: f64,
    /// `None` when too few partials were audible to measure it.
    pub b: Option<f64>,
    /// Estimated standard error of `f1_hz`.
    pub uncertainty_cents: f64,
    /// 0–1; never below [`MIN_CONFIDENCE`].
    pub confidence: f64,
    pub partials: Vec<Partial>,
    pub chorus: Chorus,
    pub dsp_version: u32,
}

/// Why there is no reading. Deliberately not a number, so it cannot pass for "0.0 cents".
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    #[error("not enough signal after the attack")]
    TooShort,
    #[error("input is clipped")]
    Clipped,
    #[error("no tone above the noise")]
    NoTone,
    #[error("sounds like the key an octave (or a twelfth) below")]
    KeyBelow,
    #[error("sounds like the key an octave above")]
    OctaveAbove,
    #[error("another note is louder")]
    OtherNote,
    #[error("reading is not certain enough")]
    Uncertain,
}

/// Partials used per register (knowledge base, 4.2).
fn partial_range(key: KeyIndex) -> std::ops::RangeInclusive<u32> {
    match key.midi() {
        ..36 => 3..=14,
        36..48 => 2..=10,
        48..60 => 1..=8,
        60..72 => 1..=6,
        72..84 => 1..=4,
        _ => 1..=1,
    }
}

/// Window for the pitch fit: long in the bass, short in the treble where tones die fast.
pub fn fit_window_s(key: KeyIndex) -> f64 {
    match key.midi() {
        ..36 => 1.0,
        36..72 => 0.6,
        _ => 0.3,
    }
}

/// Window for the needle, which has to follow the pin.
pub fn live_window_s(key: KeyIndex) -> f64 {
    match key.midi() {
        ..36 => 0.6,
        36..48 => 0.4,
        _ => 0.3,
    }
}

/// Window for telling strings apart. Longer resolves finer, but past the decay of the
/// tone it only adds noise.
pub fn chorus_window_s(key: KeyIndex) -> f64 {
    match key.midi() {
        ..72 => LONGEST_WINDOW_S,
        72..84 => 1.2,
        84..96 => 0.7,
        _ => 0.4,
    }
}

/// Reusable analyzer; keeps FFT plans between calls.
pub struct Analyzer {
    planner: RealFftPlanner<f32>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self { planner: RealFftPlanner::new() }
    }
}

impl Analyzer {
    /// `samples` start after the attack. Up to [`LONGEST_WINDOW_S`] is used.
    pub fn measure(
        &mut self,
        samples: &[f32],
        sample_rate: f64,
        req: &Request,
    ) -> Result<Measurement, Rejection> {
        let take = |s: f64| &samples[..samples.len().min((s * sample_rate) as usize)];
        if samples.len() < (MIN_WINDOW_S * sample_rate) as usize {
            return Err(Rejection::TooShort);
        }
        let fine_part = take(fit_window_s(req.key));
        if is_clipped(fine_part) {
            return Err(Rejection::Clipped);
        }
        let coarse = Spectrum::new(&mut self.planner, take(COARSE_WINDOW_S), sample_rate)
            .ok_or(Rejection::TooShort)?;
        let (f0, b) = coarse_search(&coarse, req);
        let fine =
            Spectrum::new(&mut self.planner, fine_part, sample_rate).ok_or(Rejection::TooShort)?;

        let range = partial_range(req.key);
        let mut partials = Vec::new();
        let mut points = Vec::new();
        let mut asked = 0usize;
        for n in range {
            let hz = partial_hz(f0, b, n);
            if hz > MAX_PARTIAL_HZ.min(sample_rate * 0.45) {
                break;
            }
            asked += 1;
            // Must cover one step of the coarse grid (2 cents).
            let half = (1.2 / fine.window_s).max(0.002 * hz);
            let Some(p) = fine.peak_near(hz, half).filter(|p| p.ln_snr > PARTIAL_LN_SNR) else {
                continue;
            };
            points.push(Point { n, hz: p.hz, sigma_hz: sigma_hz(&fine, p.hz, p.ln_snr) });
            partials.push(Partial { n, hz: p.hz, snr_db: p.ln_snr * 8.685_889_638 });
        }
        let mut best = match req.known_b {
            Some(b) => fit_known_b(&points, b),
            None => fit(&points, typical_b(req.key)),
        }
        .ok_or(Rejection::NoTone)?;
        let found = partials.len() as f64 / asked.max(1) as f64;
        if found < 0.34 {
            return Err(Rejection::NoTone);
        }
        check_identity(&fine, &best, &partials)?;

        let mut chorus =
            Chorus { sounding: req.sounding, pitches_hz: Vec::new(), resolution_cents: 0.0 };
        if req.sounding > 1 {
            let long =
                Spectrum::new(&mut self.planner, take(chorus_window_s(req.key)), sample_rate)
                    .ok_or(Rejection::TooShort)?;
            let split = split_strings(&long, &best, req);
            chorus.resolution_cents = split.resolution_cents;
            if let Some((pitches, refit)) = split.strings {
                chorus.pitches_hz = pitches;
                best = refit;
            }
        }
        let f1_hz = match chorus.pitches_hz.as_slice() {
            [] => best.f1_hz(),
            p if p.len() % 2 == 1 => p[p.len() / 2],
            p => (p[p.len() / 2 - 1] * p[p.len() / 2]).sqrt(),
        };
        if cents_between(f1_hz, req.expected_hz).abs() > SEARCH_CENTS + 10.0 {
            return Err(Rejection::OtherNote);
        }

        let mut snrs: Vec<f64> = partials.iter().map(|p| p.snr_db).collect();
        snrs.sort_by(f64::total_cmp);
        let by_snr = ((snrs[snrs.len() / 2] - 9.0) / 12.0).clamp(0.0, 1.0);
        // Strings a few cents apart blur the fit; that is the instrument, not a bad reading.
        let tolerated = if req.sounding > 1 { 6.0 } else { 1.5 };
        let by_error = 1.0 / (1.0 + (best.sigma_cents / tolerated).powi(2));
        let confidence = by_snr * by_error * (found / 0.6).min(1.0);
        if confidence < MIN_CONFIDENCE {
            return Err(Rejection::Uncertain);
        }
        Ok(Measurement {
            key: req.key,
            f1_hz,
            b: best.b_measured.then_some(best.b),
            uncertainty_cents: best.sigma_cents,
            confidence,
            partials,
            chorus,
            dsp_version: DSP_VERSION,
        })
    }
}

fn is_clipped(x: &[f32]) -> bool {
    // Three consecutive samples at full scale do not happen in a clean recording.
    x.windows(3).filter(|w| w.iter().all(|v| v.abs() >= 0.999)).count() > 2
}

/// Standard error of an interpolated Hann peak, with a floor for effects noise does not explain.
fn sigma_hz(s: &Spectrum, hz: f64, ln_snr: f64) -> f64 {
    (0.5 / (s.window_s * ln_snr.exp())).hypot(hz * 3e-5)
}

/// Best (F0, B) on a grid of ±200 cents by a factor of 0.3–3.5 around the typical B.
fn coarse_search(s: &Spectrum, req: &Request) -> (f64, f64) {
    let typical = req.known_b.unwrap_or_else(|| typical_b(req.key));
    let search_b = req.known_b.is_none() && *partial_range(req.key).end() > 1;
    let b_steps = if search_b { 15 } else { 1 };
    // Scores count from the noise or from 52 dB below the loudest partial, whichever is
    // higher. Counting from the noise alone, a clean recording saturates and has no peak.
    let lowest = shift_cents(req.expected_hz, -SEARCH_CENTS);
    let quietest = s.loudest_in(lowest, MAX_PARTIAL_HZ) - COARSE_RANGE_NEPERS;
    let mut best = (f64::NEG_INFINITY, req.expected_hz, typical);
    for j in 0..b_steps {
        let b = if b_steps == 1 {
            typical
        } else {
            typical * 0.3 * (3.5f64 / 0.3).powf(f64::from(j) / f64::from(b_steps - 1))
        };
        for i in -100..=100 {
            let f1 = shift_cents(req.expected_hz, f64::from(i) * SEARCH_CENTS / 100.0);
            let score: f64 = partial_range(req.key)
                .map(|n| partial_from_first(f1, b, n))
                .take_while(|hz| *hz < MAX_PARTIAL_HZ)
                .map(|hz| {
                    (s.ln_at(hz) - s.floor_at(hz).max(quietest)).clamp(0.0, COARSE_RANGE_NEPERS)
                })
                .sum();
            if score > best.0 {
                best = (score, partial_hz(f1, 0.0, 1) / (1.0 + b).sqrt(), b);
            }
        }
    }
    (best.1, best.2)
}

/// Rejects tones that merely share partials with the requested key.
fn check_identity(s: &Spectrum, fit: &Fit, partials: &[Partial]) -> Result<(), Rejection> {
    let at = |x: f64| x * fit.f0_hz * (1.0 + fit.b * x * x).sqrt();
    let level = |x: f64| {
        let hz = at(x);
        s.peak_near(hz, (1.5 / s.window_s).max(0.01 * hz))
    };
    // With B unknown only the neighbourhood of the first partial is predictable.
    let known = if fit.b_known { 8 } else { 1 };
    let own: Vec<_> = (1..=known)
        .filter(|n| at(f64::from(*n)) < MAX_PARTIAL_HZ)
        .map(|n| level(f64::from(n)))
        .collect();
    let own_amp = |i: usize| own.get(i).copied().flatten().map_or(f64::NEG_INFINITY, |p| p.ln_amp);

    // A key an octave (twelfth) below also has partials halfway (at thirds) between ours.
    for parts in [2u32, 3] {
        let (mut usable, mut hits) = (0, 0);
        for i in 0..if fit.b_known { own.len().min(6) } else { 2 } {
            for j in 1..parts {
                let x = i as f64 + f64::from(j) / f64::from(parts);
                let loudest =
                    own_amp(i).max(if i > 0 { own_amp(i - 1) } else { f64::NEG_INFINITY });
                let hz = at(x);
                // Only where a partial at -15 dB would still stand out from the noise.
                if hz < 40.0 || loudest - 1.7 < s.floor_at(hz) + PARTIAL_LN_SNR {
                    continue;
                }
                usable += 1;
                if level(x).is_some_and(|p| p.ln_snr > PARTIAL_LN_SNR && p.ln_amp > loudest - 1.7) {
                    hits += 1;
                }
            }
        }
        if usable > 0 && hits * 2 >= usable {
            return Err(Rejection::KeyBelow);
        }
    }

    // A key an octave above has only our even partials.
    let median = |odd: u32| {
        let mut v: Vec<f64> = own
            .iter()
            .enumerate()
            .filter(|(i, _)| (*i as u32 + 1) % 2 == odd && (*i > 0 || partials[0].n == 1))
            .map(|(_, p)| p.map_or(0.0, |p| p.ln_snr.max(0.0)))
            .collect();
        v.sort_by(f64::total_cmp);
        (v.len() >= 2).then(|| v[v.len() / 2])
    };
    if let (Some(odd), Some(even)) = (median(1), median(0))
        && odd < PARTIAL_LN_SNR + 0.4
        && even > odd + 2.0
    {
        return Err(Rejection::OctaveAbove);
    }

    // Anything clearly louder that is not ours means a different key was struck.
    let ours = own.iter().flatten().map(|p| p.ln_amp).fold(f64::NEG_INFINITY, f64::max);
    let hi = at(if fit.b_known { 8.5 } else { 1.9 }).min(MAX_PARTIAL_HZ);
    let foreign = s.peaks_in((0.4 * fit.f0_hz).max(60.0), hi, 0.7, 0.7).into_iter().any(|p| {
        let nearest = (1..=9)
            .map(|n| cents_between(p.hz, at(f64::from(n))).abs())
            .fold(f64::INFINITY, f64::min);
        nearest > 60.0 && p.ln_amp > ours + 0.35 && p.ln_snr > PARTIAL_LN_SNR
    });
    if foreign { Err(Rejection::OtherNote) } else { Ok(()) }
}

struct Split {
    strings: Option<(Vec<f64>, Fit)>,
    resolution_cents: f64,
}

/// Looks for the same set of separate pitches in several partials. A higher partial
/// spreads the strings further apart, but only agreement between partials is believed.
fn split_strings(s: &Spectrum, guess: &Fit, req: &Request) -> Split {
    let expected = usize::from(req.sounding);
    let separation_hz = 2.0 / s.window_s;
    let mut resolution_cents = cents_between(guess.f1_hz() + separation_hz, guess.f1_hz());
    // Per partial: number, visible peaks (strongest `expected`, lowest first).
    let mut seen: Vec<(u32, Vec<crate::spectrum::Peak>)> = Vec::new();
    for n in 1..=8u32 {
        let hz = partial_hz(guess.f0_hz, guess.b, n);
        if hz > MAX_PARTIAL_HZ {
            break;
        }
        let half = (hz * 0.05).min(0.4 * guess.f0_hz).max(separation_hz);
        let mut peaks = s.peaks_in(hz - half, hz + half, 1.7, 0.15);
        peaks.retain(|p| p.ln_snr > PARTIAL_LN_SNR + 0.7);
        if peaks.is_empty() {
            continue;
        }
        peaks.sort_by(|a, b| b.ln_amp.total_cmp(&a.ln_amp));
        peaks.truncate(expected);
        peaks.sort_by(|a, b| a.hz.total_cmp(&b.hz));
        resolution_cents = resolution_cents.min(cents_between(hz + separation_hz, hz));
        seen.push((n, peaks));
    }
    let needed = if seen.len() <= 2 { 1 } else { 2 };
    for count in (2..=expected).rev() {
        let full: Vec<_> = seen.iter().filter(|(_, p)| p.len() == count).collect();
        if full.len() < needed {
            continue;
        }
        let centre: Vec<Point> = full
            .iter()
            .map(|(n, p)| {
                let hz = (p.iter().map(|p| p.hz.ln()).sum::<f64>() / count as f64).exp();
                Point { n: *n, hz, sigma_hz: (0.1 / s.window_s).hypot(hz * 1e-4) }
            })
            .collect();
        let Some(refit) = fit(&centre, guess.b) else {
            continue;
        };
        let mut widths: Vec<f64> =
            full.iter().map(|(_, p)| cents_between(p[count - 1].hz, p[0].hz)).collect();
        widths.sort_by(f64::total_cmp);
        // Median: in a single partial noise can pass for a string.
        let width = widths[widths.len() / 2];
        // The refit sees only partials where the strings are apart. When those are just high
        // ones it has to extrapolate, while the first fit has the low partials too. Wide
        // apart strings are the opposite case: there the first fit follows the loudest one.
        let blurred = Fit { sigma_cents: guess.sigma_cents.hypot(width / 4.0), ..*guess };
        let agrees = cents_between(refit.f1_hz(), guess.f1_hz()).abs() < width + 1.0;
        let refit = if agrees && refit.sigma_cents < blurred.sigma_cents.max(1.5) {
            refit
        } else {
            blurred
        };
        // Position of each string relative to the centre, compared across partials.
        let mut pitches = Vec::with_capacity(count);
        let mut agree = true;
        for i in 0..count {
            let mut rel: Vec<f64> =
                full.iter().zip(&centre).map(|((_, p), c)| cents_between(p[i].hz, c.hz)).collect();
            rel.sort_by(f64::total_cmp);
            let mid = rel[rel.len() / 2];
            let far = rel.iter().filter(|r| (*r - mid).abs() > 0.5 * resolution_cents.max(3.0));
            agree &= far.count() * 2 < rel.len();
            pitches.push(shift_cents(refit.f1_hz(), mid));
        }
        if agree {
            return Split { strings: Some((pitches, refit)), resolution_cents };
        }
    }
    Split { strings: None, resolution_cents }
}
