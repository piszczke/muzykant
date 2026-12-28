//! The rough guess of the sounding key, over the whole keyboard.
#![allow(clippy::unwrap_used)]

use muzykant_core::{KeyIndex, display::SpectrumRows, inharmonicity::typical_b, shift_cents};
use muzykant_synth::{Environment, Note, render};

const FS: f64 = 48e3;

/// Guesses over the time a key sounds.
fn guesses(key: KeyIndex, cents: f64, snr_db: f64, low_cut_hz: f64) -> Vec<Option<KeyIndex>> {
    let f1_hz = shift_cents(key.equal_tempered_hz(440.0), cents);
    let note = Note { start_s: 0.3, ..Note::single(key.get(), f1_hz, typical_b(key)) };
    let env =
        Environment { snr_db: Some(snr_db), mic_low_cut_hz: low_cut_hz, ..Default::default() };
    let mut all = Vec::new();
    SpectrumRows::new(FS, 60.0, 440.0).push(&render(&[note], 1.4, &env), |r| all.push(r.heard));
    all
}

fn check_all(cents: f64, snr_db: f64, low_cut_hz: f64) {
    let mut wrong = Vec::new();
    for key in KeyIndex::all() {
        // Half a second after the strike the picture has to be right.
        let got = guesses(key, cents, snr_db, low_cut_hz)[48];
        if got != Some(key) {
            wrong.push((key.get(), got.map(KeyIndex::get)));
        }
    }
    println!("{cents} c, {snr_db} dB: {} of 88 wrong: {wrong:?}", wrong.len());
    assert!(wrong.len() <= 1, "{wrong:?}");
}

#[test]
fn every_key_is_recognised() {
    check_all(0.0, 35.0, 30.0);
}

#[test]
fn flat_piano_and_a_microphone_without_bass() {
    check_all(-25.0, 25.0, 150.0);
}

#[test]
fn sharp_piano_in_a_noisy_room() {
    check_all(25.0, 20.0, 80.0);
}

#[test]
fn noise_is_not_a_note() {
    let quiet = Note { start_s: 9.0, ..Note::single(49, 440.0, 7e-4) };
    let env = Environment { snr_db: Some(0.0), ..Default::default() };
    let mut heard = Vec::new();
    let mut sound = render(&[quiet], 10.0, &env);
    sound.truncate((8.5 * FS) as usize);
    SpectrumRows::new(FS, 60.0, 440.0).push(&sound, |r| heard.extend(r.heard));
    assert!(heard.is_empty(), "{heard:?}");
}
