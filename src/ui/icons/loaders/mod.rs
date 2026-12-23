mod http_loader;
mod svg_loader;

use std::sync::Arc;

use http_loader::HttpBytesLoader;
use svg_loader::MimeSvgImageLoader;

pub fn install(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);

    if !ctx.is_loader_installed(HttpBytesLoader::ID) {
        ctx.add_bytes_loader(Arc::new(HttpBytesLoader::default()));
    }

    if !ctx.is_loader_installed(MimeSvgImageLoader::ID) {
        ctx.add_image_loader(Arc::new(MimeSvgImageLoader::default()));
    }
}
