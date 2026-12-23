use egui::{IconData, Image, ImageSource, Vec2, load::Bytes};
use std::borrow::Cow;

const APP_LOGO_URI: &str = "bytes://codify/app/logo.svg";
const APP_LOGO_SVG: &[u8] = include_bytes!("../../assets/codify.svg");
const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/codify.png");

pub fn app_logo_image(size: f32) -> Image<'static> {
    Image::new(ImageSource::Bytes {
        uri: Cow::Borrowed(APP_LOGO_URI),
        bytes: Bytes::Static(APP_LOGO_SVG),
    })
    .fit_to_exact_size(Vec2::splat(size))
}

pub fn load_window_icon() -> Option<IconData> {
    eframe::icon_data::from_png_bytes(APP_ICON_PNG).ok()
}
