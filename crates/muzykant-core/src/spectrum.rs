use realfft::{RealFftPlanner, num_complex::Complex};

/// Hann-windowed, zero-padded log-magnitude spectrum with a noise floor estimate.
pub(crate) struct Spectrum {
    /// Natural log of the magnitude.
    ln: Vec<f32>,
    /// Floor sampled every third of an octave from `FLOOR_START_HZ`.
    floor: Vec<f32>,
    pub df: f64,
    pub window_s: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Peak {
    pub hz: f64,
    pub ln_amp: f64,
    /// Peak over local noise floor, nepers.
    pub ln_snr: f64,
}

const FLOOR_START_HZ: f64 = 25.0;
const FLOOR_STEPS_PER_OCTAVE: f64 = 3.0;

impl Spectrum {
    pub fn new(planner: &mut RealFftPlanner<f32>, x: &[f32], fs: f64) -> Option<Self> {
        let n = x.len();
        if n < 64 {
            return None;
        }
        let nfft = (n * 4).next_power_of_two();
        let fft = planner.plan_fft_forward(nfft);
        let mut buf = fft.make_input_vec();
        for (i, (o, v)) in buf.iter_mut().zip(x).enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            *o = (f64::from(*v) * w) as f32;
        }
        let mut out: Vec<Complex<f32>> = fft.make_output_vec();
        // Fails only on wrong buffer sizes, which the planner itself just made.
        fft.process(&mut buf, &mut out).ok()?;
        let ln: Vec<f32> = out.iter().map(|c| 0.5 * (c.norm_sqr() + 1e-20).ln()).collect();
        let df = fs / nfft as f64;
        let floor = noise_floor(&ln, df);
        Some(Self { ln, floor, df, window_s: n as f64 / fs })
    }

    pub fn floor_at(&self, hz: f64) -> f64 {
        let p = ((hz / FLOOR_START_HZ).log2() * FLOOR_STEPS_PER_OCTAVE)
            .clamp(0.0, self.floor.len() as f64 - 1.0);
        let i = (p as usize).min(self.floor.len() - 1);
        let j = (i + 1).min(self.floor.len() - 1);
        let t = p - i as f64;
        f64::from(self.floor[i]) * (1.0 - t) + f64::from(self.floor[j]) * t
    }

    pub fn ln_at(&self, hz: f64) -> f64 {
        let i = ((hz / self.df).round() as usize).min(self.ln.len() - 1);
        f64::from(self.ln[i])
    }

    pub fn loudest_in(&self, lo_hz: f64, hi_hz: f64) -> f64 {
        let (lo, hi) = self.bins(lo_hz, hi_hz);
        self.ln[lo..=hi].iter().copied().fold(f32::NEG_INFINITY, f32::max).into()
    }

    fn bins(&self, lo_hz: f64, hi_hz: f64) -> (usize, usize) {
        let last = self.ln.len() - 2;
        let lo = ((lo_hz / self.df).ceil().max(1.0) as usize).min(last);
        (lo, ((hi_hz / self.df).floor().max(1.0) as usize).clamp(lo, last))
    }

    fn peak_at(&self, k: usize) -> Peak {
        let (y0, y1, y2) =
            (f64::from(self.ln[k - 1]), f64::from(self.ln[k]), f64::from(self.ln[k + 1]));
        let curve = y0 - 2.0 * y1 + y2;
        let d = if curve < 0.0 { 0.5 * (y0 - y2) / curve } else { 0.0 };
        let hz = (k as f64 + d.clamp(-0.5, 0.5)) * self.df;
        Peak { hz, ln_amp: y1, ln_snr: y1 - self.floor_at(hz) }
    }

    /// Highest point within `half_hz`, unless it is only the slope of something outside.
    pub fn peak_near(&self, hz: f64, half_hz: f64) -> Option<Peak> {
        let (lo, hi) = self.bins(hz - half_hz, hz + half_hz);
        let k = (lo..=hi).max_by(|a, b| self.ln[*a].total_cmp(&self.ln[*b]))?;
        (self.ln[k] >= self.ln[k - 1] && self.ln[k] >= self.ln[k + 1]).then(|| self.peak_at(k))
    }

    /// Separate peaks in a band, lowest first. `depth` is how far (nepers) the valley
    /// between two peaks must drop below the smaller one; `range` how far below the
    /// strongest peak another may be.
    pub fn peaks_in(&self, lo_hz: f64, hi_hz: f64, range: f64, depth: f64) -> Vec<Peak> {
        let (lo, hi) = self.bins(lo_hz, hi_hz);
        let Some(top) = (lo..=hi).map(|k| self.ln[k]).max_by(f32::total_cmp) else {
            return Vec::new();
        };
        let mut found: Vec<usize> = Vec::new();
        let mut valley = f32::INFINITY;
        for k in lo..=hi {
            let y = self.ln[k];
            valley = valley.min(y);
            let is_top = y > self.ln[k - 1] && y >= self.ln[k + 1];
            if !is_top || f64::from(top - y) > range {
                continue;
            }
            match found.last_mut() {
                Some(last) if f64::from(self.ln[*last].min(y) - valley) < depth => {
                    if y > self.ln[*last] {
                        *last = k;
                        valley = y;
                    }
                }
                _ => {
                    found.push(k);
                    valley = y;
                }
            }
        }
        found.into_iter().map(|k| self.peak_at(k)).collect()
    }
}

/// Lower quartile over a one-octave band, so partials do not lift the estimate.
fn noise_floor(ln: &[f32], df: f64) -> Vec<f32> {
    let nyquist = df * (ln.len() - 1) as f64;
    let steps =
        ((nyquist / FLOOR_START_HZ).log2() * FLOOR_STEPS_PER_OCTAVE).floor().max(1.0) as usize;
    let mut scratch = Vec::new();
    (0..=steps)
        .map(|i| {
            let f = FLOOR_START_HZ * (i as f64 / FLOOR_STEPS_PER_OCTAVE).exp2();
            let lo = ((f / std::f64::consts::SQRT_2 / df) as usize).min(ln.len() - 2);
            let hi = ((f * std::f64::consts::SQRT_2 / df) as usize + 1).clamp(lo + 1, ln.len());
            // A few thousand bins are plenty for a quartile.
            let step = ((hi - lo) / 4096).max(1);
            scratch.clear();
            scratch.extend(ln[lo..hi].iter().step_by(step));
            let q = scratch.len() / 4;
            let (_, v, _) = scratch.select_nth_unstable_by(q, f32::total_cmp);
            // Quartile to median of a Rayleigh-distributed magnitude.
            *v + 0.44
        })
        .collect()
}
