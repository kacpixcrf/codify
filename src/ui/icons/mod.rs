pub mod app;
pub mod files;
pub mod loaders;
pub mod ui;

pub fn register_image_loaders(ctx: &egui::Context) {
    loaders::install(ctx);
}
