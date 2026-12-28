//! Stiff-string model: `f_n = n * F0 * sqrt(1 + B * n^2)`.

use crate::KeyIndex;

pub fn partial_hz(f0_hz: f64, b: f64, n: u32) -> f64 {
    let k = f64::from(n);
    k * f0_hz * (1.0 + b * k * k).sqrt()
}

/// Frequency of partial `n` of a string whose *first partial* is `f1_hz`.
pub fn partial_from_first(f1_hz: f64, b: f64, n: u32) -> f64 {
    partial_hz(f1_hz / (1.0 + b).sqrt(), b, n)
}

/// Typical B of a key (Rigaud, David, Daudet 2013). A prior for searching, not a measurement.
pub fn typical_b(key: KeyIndex) -> f64 {
    let m = f64::from(key.midi());
    (9.26e-2 * m - 13.64).exp() + (-8.9e-2 * m - 7.0).exp()
}

/// One observed partial with the standard error of its frequency.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Point {
    pub n: u32,
    pub hz: f64,
    pub sigma_hz: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fit {
    pub f0_hz: f64,
    pub b: f64,
    /// False when `b` was given or assumed instead of fitted here.
    pub b_measured: bool,
    /// False when `b` is only a guess, so higher partials cannot be predicted.
    pub b_known: bool,
    /// Standard error of the first partial.
    pub sigma_cents: f64,
}

impl Fit {
    pub fn f1_hz(&self) -> f64 {
        partial_hz(self.f0_hz, self.b, 1)
    }
}

const CENTS_PER_NEPER: f64 = 1_731.234_049_066_756;

/// Robust weighted line fit of `(f_n/n)^2 = F0^2 + F0^2 B n^2`.
///
/// Outliers go one at a time, each only if the rest fits clearly better without it. Judging
/// by residuals alone fails here: a wild high partial pulls the line towards itself.
/// With fewer than three partials B stays at `prior_b`.
pub(crate) fn fit(points: &[Point], prior_b: f64) -> Option<Fit> {
    let mut pts = points.to_vec();
    let keep_at_least = 3.max(points.len().div_ceil(2));
    while let Some((mut now, chi2)) = line_fit(&pts) {
        if pts.len() > keep_at_least && chi2 > 2.0 {
            let without = |i: usize| {
                let mut rest = pts.clone();
                rest.remove(i);
                line_fit(&rest).map(|(_, c)| (i, c))
            };
            let best = (0..pts.len()).filter_map(without).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, c)) = best
                && c < chi2 / 3.0
            {
                pts.remove(i);
                continue;
            }
        }
        // A slightly negative B is just noise around a nearly flexible string.
        if now.b < -1e-4 {
            break;
        }
        now.b = now.b.max(0.0);
        now.sigma_cents *= chi2.max(1.0).sqrt();
        return Some(now);
    }
    // Too few partials: take the lowest, where a wrong B hurts least.
    let p = points.iter().min_by_key(|p| p.n)?;
    let k2 = f64::from(p.n * p.n);
    let f0_hz = p.hz / (f64::from(p.n) * (1.0 + prior_b * k2).sqrt());
    let own = CENTS_PER_NEPER * p.sigma_hz / p.hz;
    // B is uncertain by about a factor of two.
    let from_b = 0.5 * CENTS_PER_NEPER * prior_b * (k2 - 1.0);
    Some(Fit {
        f0_hz,
        b: prior_b,
        b_measured: false,
        b_known: false,
        sigma_cents: own.hypot(from_b),
    })
}

/// Pitch alone when B is already known: weighted median over partials. Unlike the line fit
/// it has nothing to extrapolate, so it stays calm while the string is being turned.
pub(crate) fn fit_known_b(points: &[Point], b: f64) -> Option<Fit> {
    let mut est: Vec<(f64, f64)> = points
        .iter()
        .map(|p| {
            let sigma = (CENTS_PER_NEPER * p.sigma_hz / p.hz).max(0.1);
            (p.hz / partial_hz(1.0, b, p.n), 1.0 / sigma)
        })
        .collect();
    est.sort_by(|x, y| x.0.total_cmp(&y.0));
    let half = est.iter().map(|e| e.1).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    let (f0_hz, _) = *est.iter().find(|e| {
        sum += e.1;
        sum >= half
    })?;
    let mut off: Vec<f64> =
        est.iter().map(|e| (CENTS_PER_NEPER * (e.0 / f0_hz).ln()).abs()).collect();
    off.sort_by(f64::total_cmp);
    let scatter = 1.4826 * off[off.len() / 2] / (off.len() as f64).sqrt();
    let own = est.iter().map(|e| 1.0 / e.1).fold(f64::INFINITY, f64::min);
    Some(Fit { f0_hz, b, b_measured: false, b_known: true, sigma_cents: scatter.max(own) })
}

/// Plain weighted fit and its chi-square per degree of freedom.
fn line_fit(pts: &[Point]) -> Option<(Fit, f64)> {
    if pts.len() < 3 {
        return None;
    }
    let (a, c, var_f1) = line(pts).filter(|(a, ..)| *a > 0.0)?;
    let chi2: f64 = pts
        .iter()
        .map(|p| {
            let k = f64::from(p.n);
            let model = k * (a + c * k * k).max(1e-9).sqrt();
            ((p.hz - model) / p.sigma_hz).powi(2)
        })
        .sum();
    let fit = Fit {
        f0_hz: a.sqrt(),
        b: c / a,
        b_measured: true,
        b_known: true,
        sigma_cents: CENTS_PER_NEPER * var_f1.sqrt() / (2.0 * (a + c)),
    };
    Some((fit, chi2 / (pts.len() as f64 - 2.0)))
}

/// Weighted least squares; returns intercept, slope and the variance of `intercept + slope`.
fn line(pts: &[Point]) -> Option<(f64, f64, f64)> {
    let (mut s, mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in pts {
        let k = f64::from(p.n);
        let (x, y) = (k * k, (p.hz / k).powi(2));
        let w = (k * k / (2.0 * p.hz * p.sigma_hz)).powi(2);
        s += w;
        sx += w * x;
        sy += w * y;
        sxx += w * x * x;
        sxy += w * x * y;
    }
    let det = s * sxx - sx * sx;
    if !det.is_finite() || det <= f64::EPSILON * s * sxx {
        return None;
    }
    let slope = (s * sxy - sx * sy) / det;
    Some(((sy - slope * sx) / s, slope, (sxx - 2.0 * sx + s) / det))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn exact_partials_give_back_f0_and_b(f0 in 27.0..1000.0f64, b in 1e-5..1e-2f64) {
            let pts: Vec<Point> = (1..=6)
                .map(|n| Point { n, hz: partial_hz(f0, b, n), sigma_hz: 0.01 })
                .collect();
            let fit = fit(&pts, 1e-3).unwrap();
            prop_assert!((fit.f0_hz / f0 - 1.0).abs() < 1e-9);
            prop_assert!((fit.b / b - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn one_wild_partial_is_ignored() {
        let mut pts: Vec<Point> =
            (1..=8).map(|n| Point { n, hz: partial_hz(220.0, 3e-4, n), sigma_hz: 0.02 }).collect();
        pts[4].hz *= 1.01;
        let fit = fit(&pts, 1e-3).unwrap();
        assert!((fit.f1_hz() / partial_hz(220.0, 3e-4, 1) - 1.0).abs() < 1e-6);
    }
}
