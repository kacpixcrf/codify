use crate::app::codify_app::CodifyApp;
use crate::constants::layout::{
    WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH,
};
use crate::i18n::en::APP_NAME;
use crate::ui::icons::app::load_window_icon;

pub mod app;
pub mod constants;
pub mod editor;
pub mod error;
pub mod i18n;
pub mod models;
pub mod services;
pub mod state;
pub mod ui;
pub mod utils;

pub fn run() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id(APP_NAME)
        .with_decorations(false)
        .with_transparent(true)
        .with_inner_size([WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT])
        .with_min_inner_size([WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT]);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        clipboard_shortcuts: false,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(CodifyApp::new(cc)))),
    )
}
