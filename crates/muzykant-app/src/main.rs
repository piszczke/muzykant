#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Context;
use clap::Parser;
use eframe::egui;
use muzykant_app::{
    app::{App, Options},
    input::Source,
    keeper,
};
use muzykant_core::KeyIndex;

const VERSION: &str = env!("MUZYKANT_VERSION");

/// Stroik do pianina.
#[derive(Parser)]
#[command(version = VERSION, about)]
struct Args {
    /// `mic`, `synth` (pianino próbne) albo ścieżka do pliku WAV.
    #[arg(long, default_value = "mic")]
    input: String,
    /// Klawisz na start, 1–88 (A4 = 49).
    #[arg(long, default_value_t = 49)]
    key: u8,
    /// Wysokość A4 w Hz.
    #[arg(long, default_value_t = 440.0)]
    a4: f64,
    /// Mierzy czas klatki i wypisuje go co 300 klatek.
    #[arg(long)]
    frame_time: bool,
    /// Bez sygnałów dźwiękowych; nie otwiera wyjścia audio.
    #[arg(long)]
    silent: bool,
    /// Folder z bazą i nagraniami. Domyślnie w danych użytkownika.
    #[arg(long)]
    db: Option<std::path::PathBuf>,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let options = Options {
        source: Source::parse(&args.input),
        key: KeyIndex::new(args.key).context("klawisz musi mieć numer od 1 do 88")?,
        a4_hz: args.a4.clamp(380.0, 480.0),
        show_frame_time: args.frame_time,
        silent: args.silent,
        folder: args.db.unwrap_or_else(keeper::default_folder),
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
        .context("uszkodzona ikona")?;
    let viewport = egui::ViewportBuilder::default()
        .with_title(format!("muzykant {VERSION}"))
        .with_icon(icon)
        .with_inner_size([1368.0, 912.0])
        .with_min_inner_size([900.0, 640.0]);
    let native = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "muzykant",
        native,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx, options)))),
    )
    .map_err(|e| anyhow::anyhow!("nie mogę otworzyć okna: {e}"))
}
