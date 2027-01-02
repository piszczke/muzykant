mod analyze;
mod bench;
mod mic;
mod runs;
mod set;

use clap::{Parser, Subcommand};

/// Narzędzia wiersza poleceń stroika muzykant.
#[derive(Parser)]
#[command(version = env!("MUZYKANT_VERSION"), about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Mierzy nagranie WAV: uderzenia jednego klawisza albo cały zestaw testowy.
    Analyze(analyze::Args),
    /// Zapisuje nagranie całego zestawu w bazie jako nowy run.
    Import(runs::ImportArgs),
    /// Stan instrumentu z zapisanego runu.
    Report(runs::RunArgs),
    /// Mierzy zapisane nagrania runu obecnym algorytmem i porównuje; nic nie zmienia.
    Replay(runs::RunArgs),
    /// Sprawdza, czy mikrofon nie poprawia dźwięku, na nagraniu kamertonu. Wynik w JSON.
    Mic(mic::Args),
    /// Zapisuje sygnał testowy, który można zagrać z telefonu.
    MicSignal(mic::SignalArgs),
    /// Sprawdza dokładność i czas pomiaru na dźwiękach syntetycznych.
    Bench,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Analyze(args) => analyze::run(&args),
        Command::Import(args) => {
            let run = runs::import(&args)?;
            println!("Zapisane jako run {run}.");
            runs::report(&runs::RunArgs { db: args.db, run: Some(run) })
        }
        Command::Report(args) => runs::report(&args),
        Command::Replay(args) => runs::replay(&args),
        Command::Mic(args) => mic::run(&args),
        Command::MicSignal(args) => mic::write_signal(&args),
        Command::Bench => {
            bench::run();
            Ok(())
        }
    }
}
