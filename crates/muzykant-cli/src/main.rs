mod analyze;
mod bench;
mod set;

use clap::{Parser, Subcommand};

/// Narzędzia wiersza poleceń stroika muzykant.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Mierzy nagranie WAV: uderzenia jednego klawisza albo cały zestaw testowy.
    Analyze(analyze::Args),
    /// Sprawdza dokładność i czas pomiaru na dźwiękach syntetycznych.
    Bench,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Analyze(args) => analyze::run(&args),
        Command::Bench => {
            bench::run();
            Ok(())
        }
    }
}
