//! The whole app with the virtual piano: sound, threads, database and window together.
#![allow(clippy::unwrap_used)]

use eframe::egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable};
use muzykant_app::{
    app::{App, Options},
    i18n,
    input::Source,
};
use muzykant_core::KeyIndex;
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn open(folder: &Path) -> Harness<'static, App> {
    let options = Options {
        source: Source::Synth,
        key: KeyIndex::A4,
        a4_hz: 440.0,
        show_frame_time: false,
        folder: folder.into(),
    };
    Harness::builder().with_size([1368.0, 912.0]).build_eframe(|cc| App::new(&cc.egui_ctx, options))
}

fn wait_for(h: &mut Harness<'static, App>, label: &str) {
    let start = Instant::now();
    while h.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "never saw: {label}");
        std::thread::sleep(Duration::from_millis(15));
        h.step();
    }
}

fn press(h: &mut Harness<'static, App>, label: &str) {
    wait_for(h, label);
    h.get_by_label(label).click();
    h.run_steps(3);
}

#[test]
fn guided_run_saves_keys_and_resumes_after_closing() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = open(dir.path());
    press(&mut h, i18n::DIAGNOSIS);
    let name = h.get_by_role_and_label(Role::TextInput, i18n::PIANO_NAME);
    name.click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, i18n::PIANO_NAME).type_text("Próbne");
    h.run_steps(3);
    press(&mut h, i18n::BEGIN);
    // The piano plays whatever key the app asks for.
    wait_for(&mut h, &i18n::progress(2, 0));
    drop(h);

    let mut h = open(dir.path());
    press(&mut h, i18n::DIAGNOSIS);
    press(&mut h, "Próbne");
    press(&mut h, i18n::BEGIN);
    wait_for(&mut h, &i18n::progress(3, 0));
    press(&mut h, i18n::FINISH);
    wait_for(&mut h, i18n::SUSPECTS);
}
