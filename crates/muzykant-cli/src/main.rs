mod analyze;
mod bench;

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
    /// Mierzy uderzenia jednego klawisza w nagraniu WAV.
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
