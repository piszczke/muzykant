//! Microphones that are broken or too clever, and the honest one.
#![allow(clippy::unwrap_used)]

use muzykant_core::{
    mic::{
        Fault, Fitness, ForkReport, SpeakerReport, check_fork, check_speaker, fitness,
        speaker_signal,
    },
    shift_cents,
};
use muzykant_synth::{Rng, fork};

const FS: f64 = 48e3;

/// The sequence, `lag_s` late, through a room with noise.
fn heard(lag_s: f64, gain: f64, noise: f64) -> Vec<f32> {
    let mut rng = Rng::new(3);
    let mut x = vec![0.0; (lag_s * FS) as usize];
    x.extend(speaker_signal(FS));
    x.resize((14.8 * FS) as usize, 0.0);
    x.iter().map(|s| (gain * f64::from(*s) + noise * rng.normal()) as f32).collect()
}

fn speaker(x: &[f32]) -> SpeakerReport {
    check_speaker(x, FS)
}

/// Level of the last moments, as gain control sees it.
fn follow(x: &mut [f32], seconds: f64, mut gain: impl FnMut(f64, f64) -> f64) {
    let k = 1.0 / (seconds * FS);
    let mut power = 0.0;
    for (i, s) in x.iter_mut().enumerate() {
        power += k * (f64::from(*s).powi(2) - power);
        *s = (f64::from(*s) * gain(i as f64 / FS, power.sqrt())) as f32;
    }
}

/// Learns any steady sound within seconds and takes it away.
fn reduce_noise(x: &mut [f32]) {
    let (mut held, mut gain) = (0.0, 1.0);
    follow(x, 0.05, |_, level| {
        held = if level > 0.005 { held + 1.0 / FS } else { 0.0 };
        let target = if held > 1.5 { 0.05 } else { 1.0 };
        gain += (target - gain) / (0.5 * FS);
        gain
    });
}

fn fork_report(x: &[f32]) -> ForkReport {
    check_fork(x, FS, 440.0)
}

#[test]
fn an_honest_microphone_passes_at_any_delay_and_volume() {
    for (lag, gain, noise) in [(0.0, 1.0, 1e-3), (0.31, 0.3, 3e-4), (1.7, 0.1, 1e-4)] {
        let r = speaker(&heard(lag, gain, noise));
        assert_eq!(r.faults, [], "{lag} {r:?}");
        assert!(r.scale_db.iter().all(Option::is_some));
        assert!((r.step_db.unwrap() - 20.0).abs() < 1.0, "{r:?}");
        assert!(r.long_db.unwrap().abs() < 0.5 && r.cents.unwrap().abs() < 0.1, "{r:?}");
        assert!((r.noise_db - 20.0 * noise.log10()).abs() < 1.0, "{r:?}");
    }
}

#[test]
fn a_speaker_without_bass_is_not_a_fault_of_the_microphone() {
    let mut x = heard(0.2, 0.5, 1e-3);
    // First order twice, at 400 Hz.
    for _ in 0..2 {
        let (mut low, k) = (0.0f32, (std::f64::consts::TAU * 400.0 / FS) as f32);
        for s in &mut x {
            low += k * (*s - low);
            *s -= low;
        }
    }
    assert_eq!(speaker(&x).faults, []);
}

#[test]
fn nothing_at_all_and_only_noise_are_told_apart() {
    assert_eq!(speaker(&vec![0.0; 700_000]).faults, [Fault::Silent]);
    assert_eq!(speaker(&heard(0.2, 0.0, 1e-3)).faults, [Fault::NotHeard]);
    assert_eq!(speaker(&[]).faults, [Fault::Silent]);
    assert_eq!(fork_report(&vec![0.0; 700_000]).faults, [Fault::Silent]);
    assert_eq!(fork_report(&heard(0.0, 0.0, 1e-3)).faults, [Fault::NotHeard]);
}

#[test]
fn noise_reduction_is_found_by_the_long_tone() {
    let mut x = heard(0.2, 0.5, 1e-3);
    reduce_noise(&mut x);
    let r = speaker(&x);
    assert!(r.faults.iter().any(|f| matches!(f, Fault::LongTone(d) if *d < -10.0)), "{r:?}");
}

#[test]
fn automatic_gain_is_found_by_the_step() {
    let mut x = heard(0.2, 0.5, 1e-3);
    follow(&mut x, 0.2, |_, level| (0.05 / level.max(1e-3)).powf(0.7));
    let r = speaker(&x);
    assert!(r.faults.iter().any(|f| matches!(f, Fault::Step(d) if *d < 12.0)), "{r:?}");
}

#[test]
fn a_gate_leaves_zeros_behind() {
    let mut x = heard(0.2, 0.5, 1e-3);
    follow(&mut x, 0.02, |_, level| f64::from(level > 4e-3));
    let r = speaker(&x);
    assert!(r.faults.contains(&Fault::Gated), "{r:?}");
}

#[test]
fn phone_quality_and_clipping_are_reported() {
    let fs = 16e3;
    let mut x = speaker_signal(fs);
    let mut rng = Rng::new(3);
    x.iter_mut().for_each(|s| *s += (1e-3 * rng.normal()) as f32);
    let r = check_speaker(&x, fs);
    assert!(r.faults.iter().any(|f| matches!(f, Fault::NarrowBand(_))), "{r:?}");

    let loud: Vec<f32> = heard(0.2, 6.0, 1e-3).iter().map(|s| s.clamp(-1.0, 1.0)).collect();
    assert!(speaker(&loud).faults.contains(&Fault::Clipped));
}

#[test]
fn a_wrong_clock_is_measured() {
    // Everything ten cents too high, as when the sampling rate is not what it says.
    let r = check_speaker(&heard(0.2, 0.5, 1e-3), shift_cents(FS, 10.0));
    assert!(r.faults.iter().any(|f| matches!(f, Fault::Pitch(c) if (c - 10.0).abs() < 0.2)));
}

#[test]
fn a_fork_gives_its_pitch_and_passes() {
    for (off, fade, start, noise) in
        [(0.0, 3.0, 2.0, 1e-3), (-2.5, 1.0, 0.3, 3e-3), (3.1, 6.0, 5.0, 1e-3)]
    {
        let x = fork(shift_cents(440.0, off), fade, start, 15.0, noise, 48_000);
        let r = fork_report(&x);
        assert_eq!(r.faults, [], "{off} {r:?}");
        assert!((r.cents.unwrap() - off).abs() < 0.1, "{off} {r:?}");
        assert!((r.fade_db_per_s.unwrap() - fade).abs() < 0.5, "{r:?}");
    }
}

#[test]
fn a_fork_finds_a_wrong_pitch_noise_reduction_and_gain() {
    let clean = fork(440.0, 3.0, 1.0, 15.0, 1e-3, 48_000);
    let far = fork(shift_cents(440.0, 30.0), 3.0, 1.0, 15.0, 1e-3, 48_000);
    assert!(matches!(fork_report(&far).faults[..], [Fault::Pitch(c)] if (c - 30.0).abs() < 0.1));

    let mut reduced = clean.clone();
    reduce_noise(&mut reduced);
    let r = fork_report(&reduced);
    assert!(matches!(r.faults[..], [Fault::Unsteady | Fault::CutOff(_)]), "{r:?}");

    let mut levelled = clean;
    follow(&mut levelled, 0.1, |_, level| 0.05 / level.max(2e-3));
    let r = fork_report(&levelled);
    assert!(r.faults.contains(&Fault::NotFading), "{r:?}");
}

#[test]
fn a_fork_heard_too_briefly_has_to_be_repeated() {
    let short = fork(440.0, 3.0, 0.5, 2.5, 1e-3, 48_000);
    assert_eq!(fork_report(&short).faults, [Fault::Unsteady]);
}

#[test]
fn a_clean_fork_clears_the_microphone_of_what_the_speaker_did() {
    let clean_fork = fork_report(&fork(440.0, 3.0, 1.0, 15.0, 1e-3, 48_000));
    let missed = fork_report(&heard(0.0, 0.0, 1e-3));
    let far = check_fork(&fork(440.0, 3.0, 1.0, 15.0, 1e-3, 48_000), FS, 450.0);
    let clean = speaker(&heard(0.2, 0.5, 1e-3));
    let with = |fault| SpeakerReport { faults: vec![fault], ..clean.clone() };
    for (s, f, expected) in [
        (None, None, Fitness::NeedsFork),
        (Some(&clean), None, Fitness::NeedsFork),
        (Some(&clean), Some(&missed), Fitness::NeedsFork),
        (None, Some(&clean_fork), Fitness::NeedsSpeaker),
        (Some(&clean), Some(&clean_fork), Fitness::Good),
        (Some(&with(Fault::LongTone(-9.0))), Some(&clean_fork), Fitness::SpeakerInDoubt),
        (Some(&with(Fault::NotHeard)), Some(&clean_fork), Fitness::SpeakerInDoubt),
        (Some(&with(Fault::Gated)), Some(&clean_fork), Fitness::Bad),
        (Some(&clean), Some(&far), Fitness::Bad),
    ] {
        assert_eq!(fitness(s, f), expected, "{s:?} {f:?}");
    }
}
