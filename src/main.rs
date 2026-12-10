#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console window on Windows release builds

mod app;
mod commands;
mod controls;
mod editor;
mod extensions;
mod extensions_page;
mod find;
mod findbar;
mod i18n;
mod icons;
mod languages;
mod markdown;
mod motion;
mod palette;
mod search;
mod settings;
mod settings_page;
mod sidebar;
mod syntax;
mod terminal;
mod theme;
mod titlebar;
mod welcome;
mod workspace;

fn main() -> eframe::Result {
    // `codix path` opens that folder, or that file and its folder.
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from);

    // TERM and COLORTERM for the shells of the integrated terminal (before any thread starts).
    alacritty_terminal::tty::setup_env();

    let options = eframe::NativeOptions {
        viewport: titlebar::viewport(eframe::egui::ViewportBuilder::default())
            .with_title("codix")
            .with_app_id("codix")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([720.0, 480.0])
            .with_drag_and_drop(true)
            .with_icon(std::sync::Arc::new(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/codix.png"))
                    .expect("bundled icon is a valid PNG"),
            )),
        ..Default::default()
    };
    eframe::run_native(
        "codix",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, open)))),
    )
}
