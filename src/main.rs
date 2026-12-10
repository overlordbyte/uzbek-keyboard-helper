//! O'zbek Keyboard Helper: types `ş ç ö ğ` when you type `sh ch o' g'`.

// No console window in release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() -> eframe::Result {
    use std::sync::Arc;

    use eframe::egui;
    use uzbek_keyboard_helper::{icon, settings, settings::Settings, shared::Shared};
    use win::{autostart, instance};

    const TITLE: &str = "O'zbek Keyboard Helper";

    let Some(_instance) = instance::acquire() else {
        if !instance::activate_existing() {
            win::message_box(TITLE, "O'zbek Keyboard Helper allaqachon ishlamoqda.");
        }
        return Ok(());
    };

    let start_hidden = std::env::args().any(|a| a == autostart::MINIMIZED_FLAG);
    let settings_path = settings::default_path();
    let loaded = settings_path
        .as_deref()
        .map(Settings::load)
        .transpose()
        .ok()
        .flatten()
        .flatten();
    let first_run = loaded.is_none();
    let settings = loaded.unwrap_or_default();

    if first_run {
        // Like v1: register for auto-start on first launch. The user can turn
        // it off in the window, and that choice is kept from then on.
        let _ = autostart::set_enabled(true);
        if let Some(path) = &settings_path {
            let _ = settings.save(path);
        }
    } else {
        autostart::repair();
    }

    let shared = Arc::new(Shared::new(&settings));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([440.0, 680.0])
            .with_min_inner_size([400.0, 460.0])
            .with_maximize_button(false)
            .with_visible(!start_hidden)
            .with_icon(egui::IconData {
                rgba: icon::rgba(64, true),
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };

    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::App::new(
                cc,
                ui::Startup {
                    settings,
                    settings_path,
                    shared,
                },
            )))
        }),
    )
}

#[cfg(not(windows))]
fn main() {
    eprintln!("O'zbek Keyboard Helper faqat Windows'da ishlaydi. Testlar uchun: cargo test");
    std::process::exit(1);
}
