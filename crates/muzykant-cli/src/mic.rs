//! The microphone test on recordings made elsewhere.

use anyhow::Context;
use muzykant_core::mic::{check_fork, check_speaker, speaker_signal};
use std::path::PathBuf;

#[derive(clap::Args)]
pub struct Args {
    /// Nagranie WAV: kamerton albo, z opcją `--signal`, sygnał testowy.
    pub input: PathBuf,
    /// Częstotliwość wybita na kamertonie, w Hz.
    #[arg(long, default_value_t = 440.0)]
    pub fork: f64,
    /// W nagraniu jest sygnał z `mic-signal`, zagrany z głośnika lub telefonu.
    #[arg(long, conflicts_with = "fork")]
    pub signal: bool,
}

#[derive(clap::Args)]
pub struct SignalArgs {
    /// Plik WAV do utworzenia.
    pub output: PathBuf,
}

pub fn run(args: &Args) -> anyhow::Result<()> {
    if !(200.0..=1100.0).contains(&args.fork) {
        anyhow::bail!("kamerton musi mieć od 200 do 1100 Hz");
    }
    let r = muzykant_store::wav::read(&args.input)
        .with_context(|| format!("nie mogę wczytać {}", args.input.display()))?;
    let fs = f64::from(r.sample_rate);
    let report = if args.signal {
        serde_json::to_string_pretty(&check_speaker(&r.samples, fs))?
    } else {
        serde_json::to_string_pretty(&check_fork(&r.samples, fs, args.fork))?
    };
    println!("{report}");
    Ok(())
}

pub fn write_signal(args: &SignalArgs) -> anyhow::Result<()> {
    const RATE: u32 = 48_000;
    muzykant_store::wav::write(&args.output, RATE, &speaker_signal(f64::from(RATE)))
        .with_context(|| format!("nie mogę zapisać {}", args.output.display()))
}
