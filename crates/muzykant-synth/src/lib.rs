//! Synthetic piano tones with known ground truth.
//!
//! Deliberately independent of `muzykant-core`: it restates the string model on
//! its own so that a mistake in the core cannot cancel itself out in tests.

mod fork;
mod piano;
mod rng;
pub use fork::fork;
pub use piano::VirtualPiano;
pub use rng::Rng;

use std::f64::consts::TAU;

/// Equal-tempered frequency of a 1–88 key. Only a convenient origin for detuning.
pub fn equal_tempered_hz(key: u8, a4_hz: f64) -> f64 {
    a4_hz * ((f64::from(key) - 49.0) / 12.0).exp2()
}

/// Plausible inharmonicity of a key (Rigaud, David, Daudet 2013).
pub fn typical_b(key: u8) -> f64 {
    let m = f64::from(key) + 20.0;
    (9.26e-2 * m - 13.64).exp() + (-8.9e-2 * m - 7.0).exp()
}

/// One struck key.
#[derive(Clone, Debug)]
pub struct Note {
    /// 1–88, decides decay time and brightness.
    pub key: u8,
    /// True first-partial frequency of each sounding string, left to right.
    pub strings_hz: Vec<f64>,
    pub b: f64,
    pub start_s: f64,
    /// Linear gain; 1.0 is the reference strike.
    pub gain: f64,
}

impl Note {
    pub fn single(key: u8, f1_hz: f64, b: f64) -> Self {
        Self { key, strings_hz: vec![f1_hz], b, start_s: 0.0, gain: 1.0 }
    }

    /// Frequency of partial `n` of a string with first partial `f1_hz`.
    pub fn partial_hz(&self, f1_hz: f64, n: u32) -> f64 {
        let n2 = f64::from(n * n);
        f64::from(n) * f1_hz * ((1.0 + self.b * n2) / (1.0 + self.b)).sqrt()
    }
}

/// Room and microphone.
#[derive(Clone, Copy, Debug)]
pub struct Environment {
    pub sample_rate: u32,
    /// Pink noise level relative to the loudest reference strike; `None` = no noise, no hum.
    pub snr_db: Option<f64>,
    /// Second-order low cut of a laptop microphone; 0 disables it.
    pub mic_low_cut_hz: f64,
    pub seed: u64,
}

impl Default for Environment {
    fn default() -> Self {
        Self { sample_rate: 48_000, snr_db: Some(20.0), mic_low_cut_hz: 200.0, seed: 1 }
    }
}

fn interp(x: f64, xs: [f64; 3], ys: [f64; 3]) -> f64 {
    let i = usize::from(x > xs[1]);
    let t = ((x - xs[i]) / (xs[i + 1] - xs[i])).clamp(0.0, 1.0);
    ys[i] + t * (ys[i + 1] - ys[i])
}

/// Renders notes into one buffer of `duration_s`.
///
/// Partial amplitudes and phases are random per string but fixed by the seed.
pub fn render(notes: &[Note], duration_s: f64, env: &Environment) -> Vec<f32> {
    let fs = f64::from(env.sample_rate);
    let len = (duration_s * fs).round() as usize;
    let mut rng = Rng::new(env.seed);
    let mut out = vec![0.0f64; len];
    let mut reference = 0.0f64;

    for note in notes {
        let start = (note.start_s * fs).round() as usize;
        if start >= len {
            continue;
        }
        let m = f64::from(note.key) + 20.0;
        let slope_db = interp(m, [21.0, 60.0, 108.0], [1.5, 5.0, 14.0]);
        let mut tone = vec![0.0f64; len - start];
        // Strings of one key share the hammer, hence the partial amplitudes, up to a small variation.
        let shape: Vec<f64> = (0..40).map(|_| 4.0 * rng.normal()).collect();
        for &f1 in &note.strings_hz {
            let string_gain = 0.6 + 0.4 * rng.uniform();
            for n in 1..=40u32 {
                let f = note.partial_hz(f1, n);
                if f > 14_000.0_f64.min(fs * 0.45) {
                    break;
                }
                let k = f64::from(n);
                let mut a = 10f64.powf((shape[n as usize - 1] - slope_db * (k - 1.0)) / 20.0);
                if env.mic_low_cut_hz > 0.0 {
                    let r = f / env.mic_low_cut_hz;
                    a *= r * r / (1.0 + r.powi(4)).sqrt();
                }
                let t60 = 12.0 * (-(m - 21.0) / 18.0).exp2() / (1.0 + 0.08 * (k - 1.0));
                add_partial(
                    &mut tone,
                    a * string_gain,
                    f / fs,
                    6.91 / (t60 * fs),
                    rng.uniform() * TAU,
                );
            }
        }
        let head = &tone[..tone.len().min((0.3 * fs) as usize)];
        let rms = (head.iter().map(|x| x * x).sum::<f64>() / head.len() as f64).sqrt();
        // Every strike has the same loudness at the microphone before `gain`.
        let scale = if rms > 0.0 { 0.1 * note.gain / rms } else { 0.0 };
        reference = reference.max(0.1 * note.gain);
        // 2 ms hammer ramp instead of a step.
        let ramp = 0.002 * fs;
        for (i, (o, x)) in out[start..].iter_mut().zip(&tone).enumerate() {
            *o += x * scale * (i as f64 / ramp).min(1.0);
        }
    }

    if let Some(snr) = env.snr_db {
        let level = if reference > 0.0 { reference } else { 0.1 } * 10f64.powf(-snr / 20.0);
        add_noise(&mut out, level, fs, &mut rng);
    }
    out.into_iter().map(|x| x as f32).collect()
}

fn add_partial(out: &mut [f64], amp: f64, cycles_per_sample: f64, decay: f64, phase: f64) {
    let r = (-decay).exp();
    let (s, c) = (TAU * cycles_per_sample).sin_cos();
    let (rc, rs) = (r * c, r * s);
    let (mut re, mut im) = (amp * phase.cos(), amp * phase.sin());
    for o in out {
        *o += im;
        (re, im) = (re * rc - im * rs, re * rs + im * rc);
    }
}

/// Pink noise (Paul Kellet's filter) plus 50 Hz mains hum with two harmonics.
fn add_noise(out: &mut [f64], level: f64, fs: f64, rng: &mut Rng) {
    let mut b = [0.0f64; 7];
    let mut pink = Vec::with_capacity(out.len());
    for _ in 0..out.len() {
        let w = rng.normal();
        b[0] = 0.99886 * b[0] + w * 0.0555179;
        b[1] = 0.99332 * b[1] + w * 0.0750759;
        b[2] = 0.96900 * b[2] + w * 0.1538520;
        b[3] = 0.86650 * b[3] + w * 0.3104856;
        b[4] = 0.55000 * b[4] + w * 0.5329522;
        b[5] = -0.7616 * b[5] - w * 0.0168980;
        pink.push(b.iter().sum::<f64>() + w * 0.5362);
        b[6] = w * 0.115926;
    }
    let rms = (pink.iter().map(|x| x * x).sum::<f64>() / pink.len().max(1) as f64).sqrt();
    if rms > 0.0 {
        for (o, p) in out.iter_mut().zip(&pink) {
            *o += p * level / rms;
        }
    }
    for h in [50.0, 100.0, 150.0] {
        add_partial(out, 0.3 * level, h / fs, 0.0, rng.uniform() * TAU);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plain DFT at one frequency; no FFT library, so the check stays independent.
    fn magnitude(x: &[f32], f: f64, fs: f64) -> f64 {
        let n = x.len() as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let i = i as f64;
            let w = 0.5 - 0.5 * (TAU * i / n).cos();
            let (s, c) = (TAU * f * i / fs).sin_cos();
            re += f64::from(*v) * w * c;
            im += f64::from(*v) * w * s;
        }
        re.hypot(im)
    }

    #[test]
    fn partials_sit_where_the_stiff_string_formula_says() {
        let env = Environment { sample_rate: 12_000, snr_db: None, mic_low_cut_hz: 0.0, seed: 1 };
        for key in [13u8, 37, 49, 61] {
            let b = typical_b(key);
            let f1 = equal_tempered_hz(key, 440.0);
            let x = render(&[Note::single(key, f1, b)], 1.0, &env);
            let f0 = f1 / (1.0 + b).sqrt();
            for n in 1..=5u32 {
                let k = f64::from(n);
                let truth = k * f0 * (1.0 + b * k * k).sqrt();
                let best = (-30..=30)
                    .map(|i| truth + f64::from(i) * 0.1)
                    .max_by(|a, c| magnitude(&x, *a, 12e3).total_cmp(&magnitude(&x, *c, 12e3)))
                    .unwrap();
                assert!((best - truth).abs() <= 0.1, "key {key} partial {n}: {best} vs {truth}");
            }
        }
    }

    #[test]
    fn same_seed_same_samples_and_snr_is_as_requested() {
        let note = Note::single(49, 440.0, 7e-4);
        let env = Environment { snr_db: Some(20.0), ..Default::default() };
        let a = render(std::slice::from_ref(&note), 0.5, &env);
        assert_eq!(a, render(std::slice::from_ref(&note), 0.5, &env));
        let clean = render(&[note], 0.5, &Environment { snr_db: None, ..env });
        let rms = |x: &[f64]| (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
        let noise: Vec<f64> = a.iter().zip(&clean).map(|(x, y)| f64::from(x - y)).collect();
        let snr = 20.0 * (0.1 / rms(&noise)).log10();
        assert!((snr - 20.0).abs() < 1.0, "{snr}");
    }
}
