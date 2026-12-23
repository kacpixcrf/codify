use crate::models::editor::FileIconKind;
use crate::ui::theme::colors::{
    ICON_C, ICON_CPP, ICON_CSHARP, ICON_CSS, ICON_DOCKER, ICON_ENV, ICON_GENERIC, ICON_GIT,
    ICON_GO, ICON_HTML, ICON_JAVA, ICON_JS, ICON_JSON, ICON_MARKDOWN, ICON_PHP, ICON_PYTHON,
    ICON_RUST, ICON_SCSS, ICON_SHELL, ICON_SQL, ICON_SVG, ICON_TOML, ICON_TS, ICON_XML, ICON_YAML,
};
use egui::{Color32, Image, ImageSource, Vec2, load::Bytes};
use std::borrow::Cow;

const SVG_C: &[u8] = include_bytes!("../../assets/icons/files/c.svg");
const SVG_CPP: &[u8] = include_bytes!("../../assets/icons/files/cpp.svg");
const SVG_CSHARP: &[u8] = include_bytes!("../../assets/icons/files/csharp.svg");
const SVG_CSS: &[u8] = include_bytes!("../../assets/icons/files/css.svg");
const SVG_DOCKER: &[u8] = include_bytes!("../../assets/icons/files/docker.svg");
const SVG_ENV: &[u8] = include_bytes!("../../assets/icons/files/env.svg");
const SVG_GENERIC: &[u8] = include_bytes!("../../assets/icons/files/generic.svg");
const SVG_GIT: &[u8] = include_bytes!("../../assets/icons/files/git.svg");
const SVG_GO: &[u8] = include_bytes!("../../assets/icons/files/go.svg");
const SVG_HTML: &[u8] = include_bytes!("../../assets/icons/files/html.svg");
const SVG_JAVA: &[u8] = include_bytes!("../../assets/icons/files/java.svg");
const SVG_JS: &[u8] = include_bytes!("../../assets/icons/files/js.svg");
const SVG_JSON: &[u8] = include_bytes!("../../assets/icons/files/json.svg");
const SVG_MARKDOWN: &[u8] = include_bytes!("../../assets/icons/files/markdown.svg");
const SVG_PHP: &[u8] = include_bytes!("../../assets/icons/files/php.svg");
const SVG_PYTHON: &[u8] = include_bytes!("../../assets/icons/files/python.svg");
const SVG_RUST: &[u8] = include_bytes!("../../assets/icons/files/rust.svg");
const SVG_SCSS: &[u8] = include_bytes!("../../assets/icons/files/scss.svg");
const SVG_SHELL: &[u8] = include_bytes!("../../assets/icons/files/shell.svg");
const SVG_SQL: &[u8] = include_bytes!("../../assets/icons/files/sql.svg");
const SVG_SVG: &[u8] = include_bytes!("../../assets/icons/files/svg.svg");
const SVG_TOML: &[u8] = include_bytes!("../../assets/icons/files/toml.svg");
const SVG_TS: &[u8] = include_bytes!("../../assets/icons/files/ts.svg");
const SVG_XML: &[u8] = include_bytes!("../../assets/icons/files/xml.svg");
const SVG_YAML: &[u8] = include_bytes!("../../assets/icons/files/yaml.svg");

fn file_icon_asset(kind: FileIconKind) -> (&'static str, &'static [u8], Color32) {
    match kind {
        FileIconKind::C => ("bytes://codify/files/c.svg", SVG_C, ICON_C),
        FileIconKind::Cpp => ("bytes://codify/files/cpp.svg", SVG_CPP, ICON_CPP),
        FileIconKind::CSharp => ("bytes://codify/files/csharp.svg", SVG_CSHARP, ICON_CSHARP),
        FileIconKind::Css => ("bytes://codify/files/css.svg", SVG_CSS, ICON_CSS),
        FileIconKind::Docker => ("bytes://codify/files/docker.svg", SVG_DOCKER, ICON_DOCKER),
        FileIconKind::Env => ("bytes://codify/files/env.svg", SVG_ENV, ICON_ENV),
        FileIconKind::Generic => ("bytes://codify/files/generic.svg", SVG_GENERIC, ICON_GENERIC),
        FileIconKind::Git => ("bytes://codify/files/git.svg", SVG_GIT, ICON_GIT),
        FileIconKind::Go => ("bytes://codify/files/go.svg", SVG_GO, ICON_GO),
        FileIconKind::Html => ("bytes://codify/files/html.svg", SVG_HTML, ICON_HTML),
        FileIconKind::Java => ("bytes://codify/files/java.svg", SVG_JAVA, ICON_JAVA),
        FileIconKind::Javascript => ("bytes://codify/files/js.svg", SVG_JS, ICON_JS),
        FileIconKind::Json => ("bytes://codify/files/json.svg", SVG_JSON, ICON_JSON),
        FileIconKind::Markdown => (
            "bytes://codify/files/markdown.svg",
            SVG_MARKDOWN,
            ICON_MARKDOWN,
        ),
        FileIconKind::Php => ("bytes://codify/files/php.svg", SVG_PHP, ICON_PHP),
        FileIconKind::Python => ("bytes://codify/files/python.svg", SVG_PYTHON, ICON_PYTHON),
        FileIconKind::Rust => ("bytes://codify/files/rust.svg", SVG_RUST, ICON_RUST),
        FileIconKind::Scss => ("bytes://codify/files/scss.svg", SVG_SCSS, ICON_SCSS),
        FileIconKind::Shell => ("bytes://codify/files/shell.svg", SVG_SHELL, ICON_SHELL),
        FileIconKind::Sql => ("bytes://codify/files/sql.svg", SVG_SQL, ICON_SQL),
        FileIconKind::Svg => ("bytes://codify/files/svg.svg", SVG_SVG, ICON_SVG),
        FileIconKind::Toml => ("bytes://codify/files/toml.svg", SVG_TOML, ICON_TOML),
        FileIconKind::Typescript => ("bytes://codify/files/ts.svg", SVG_TS, ICON_TS),
        FileIconKind::Xml => ("bytes://codify/files/xml.svg", SVG_XML, ICON_XML),
        FileIconKind::Yaml => ("bytes://codify/files/yaml.svg", SVG_YAML, ICON_YAML),
    }
}

pub fn file_icon_image(kind: FileIconKind, size: f32) -> Image<'static> {
    let (uri, bytes, tint) = file_icon_asset(kind);
    Image::new(ImageSource::Bytes {
        uri: Cow::Borrowed(uri),
        bytes: Bytes::Static(bytes),
    })
    .tint(tint)
    .fit_to_exact_size(Vec2::splat(size))
}
