use crate::constants::animation::SPINNER_PERIOD_SEC;
use crate::ui::theme::colors::palette;
use egui::{Color32, Image, ImageSource, Vec2, load::Bytes};
use std::borrow::Cow;
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiIcon {
    AlertCircle,
    Agent,
    ArrowDown,
    ArrowUp,
    Check,
    CheckCircle,
    ChevronRight,
    Close,
    CollapseAll,
    DirtyDot,
    Explorer,
    Eye,
    EyeOff,
    MatchCase,
    More,
    NewFile,
    NewFolder,
    OpenFile,
    OpenFolder,
    PreserveCase,
    Preview,
    Refresh,
    Regex,
    Replace,
    ReplaceAll,
    Search,
    SelectionSearch,
    Settings,
    SpinnerTrack,
    SpinnerArc,
    WholeWord,
    WindowDot,
}

const SVG_ALERT_CIRCLE: &[u8] = include_bytes!("../../assets/icons/ui/alert_circle.svg");
const SVG_AGENT: &[u8] = include_bytes!("../../assets/icons/ui/agent.svg");
const SVG_ARROW_DOWN: &[u8] = include_bytes!("../../assets/icons/ui/arrow_down.svg");
const SVG_ARROW_UP: &[u8] = include_bytes!("../../assets/icons/ui/arrow_up.svg");
const SVG_CHECK: &[u8] = include_bytes!("../../assets/icons/ui/check.svg");
const SVG_CHECK_CIRCLE: &[u8] = include_bytes!("../../assets/icons/ui/check_circle.svg");
const SVG_CHEVRON_RIGHT: &[u8] = include_bytes!("../../assets/icons/ui/chevron_right.svg");
const SVG_CLOSE: &[u8] = include_bytes!("../../assets/icons/ui/close.svg");
const SVG_COLLAPSE_ALL: &[u8] = include_bytes!("../../assets/icons/ui/collapse_all.svg");
const SVG_DIRTY_DOT: &[u8] = include_bytes!("../../assets/icons/ui/dirty_dot.svg");
const SVG_EXPLORER: &[u8] = include_bytes!("../../assets/icons/ui/explorer.svg");
const SVG_EYE: &[u8] = include_bytes!("../../assets/icons/ui/eye.svg");
const SVG_EYE_OFF: &[u8] = include_bytes!("../../assets/icons/ui/eye_off.svg");
const SVG_MATCH_CASE: &[u8] = include_bytes!("../../assets/icons/ui/match_case.svg");
const SVG_MORE: &[u8] = include_bytes!("../../assets/icons/ui/more.svg");
const SVG_NEW_FILE: &[u8] = include_bytes!("../../assets/icons/ui/new_file.svg");
const SVG_NEW_FOLDER: &[u8] = include_bytes!("../../assets/icons/ui/new_folder.svg");
const SVG_OPEN_FILE: &[u8] = include_bytes!("../../assets/icons/ui/open_file.svg");
const SVG_OPEN_FOLDER: &[u8] = include_bytes!("../../assets/icons/ui/open_folder.svg");
const SVG_PRESERVE_CASE: &[u8] = include_bytes!("../../assets/icons/ui/preserve_case.svg");
const SVG_PREVIEW: &[u8] = include_bytes!("../../assets/icons/ui/preview.svg");
const SVG_REFRESH: &[u8] = include_bytes!("../../assets/icons/ui/refresh.svg");
const SVG_REGEX: &[u8] = include_bytes!("../../assets/icons/ui/regex.svg");
const SVG_REPLACE: &[u8] = include_bytes!("../../assets/icons/ui/replace.svg");
const SVG_REPLACE_ALL: &[u8] = include_bytes!("../../assets/icons/ui/replace_all.svg");
const SVG_SEARCH: &[u8] = include_bytes!("../../assets/icons/ui/search.svg");
const SVG_SELECTION_SEARCH: &[u8] = include_bytes!("../../assets/icons/ui/selection_search.svg");
const SVG_SETTINGS: &[u8] = include_bytes!("../../assets/icons/ui/settings.svg");
const SVG_SPINNER_TRACK: &[u8] = include_bytes!("../../assets/icons/ui/spinner_track.svg");
const SVG_SPINNER_ARC: &[u8] = include_bytes!("../../assets/icons/ui/spinner_arc.svg");
const SVG_WHOLE_WORD: &[u8] = include_bytes!("../../assets/icons/ui/whole_word.svg");
const SVG_WINDOW_DOT: &[u8] = include_bytes!("../../assets/icons/ui/window_dot.svg");

fn ui_icon_asset(icon: UiIcon) -> (&'static str, &'static [u8]) {
    match icon {
        UiIcon::AlertCircle => ("bytes://codify/ui/alert_circle.svg", SVG_ALERT_CIRCLE),
        UiIcon::Agent => ("bytes://codify/ui/agent.svg", SVG_AGENT),
        UiIcon::ArrowDown => ("bytes://codify/ui/arrow_down.svg", SVG_ARROW_DOWN),
        UiIcon::ArrowUp => ("bytes://codify/ui/arrow_up.svg", SVG_ARROW_UP),
        UiIcon::Check => ("bytes://codify/ui/check.svg", SVG_CHECK),
        UiIcon::CheckCircle => ("bytes://codify/ui/check_circle.svg", SVG_CHECK_CIRCLE),
        UiIcon::ChevronRight => ("bytes://codify/ui/chevron_right.svg", SVG_CHEVRON_RIGHT),
        UiIcon::Close => ("bytes://codify/ui/close.svg", SVG_CLOSE),
        UiIcon::CollapseAll => ("bytes://codify/ui/collapse_all.svg", SVG_COLLAPSE_ALL),
        UiIcon::DirtyDot => ("bytes://codify/ui/dirty_dot.svg", SVG_DIRTY_DOT),
        UiIcon::Explorer => ("bytes://codify/ui/explorer.svg", SVG_EXPLORER),
        UiIcon::Eye => ("bytes://codify/ui/eye.svg", SVG_EYE),
        UiIcon::EyeOff => ("bytes://codify/ui/eye_off.svg", SVG_EYE_OFF),
        UiIcon::MatchCase => ("bytes://codify/ui/match_case.svg", SVG_MATCH_CASE),
        UiIcon::More => ("bytes://codify/ui/more.svg", SVG_MORE),
        UiIcon::NewFile => ("bytes://codify/ui/new_file.svg", SVG_NEW_FILE),
        UiIcon::NewFolder => ("bytes://codify/ui/new_folder.svg", SVG_NEW_FOLDER),
        UiIcon::OpenFile => ("bytes://codify/ui/open_file.svg", SVG_OPEN_FILE),
        UiIcon::OpenFolder => ("bytes://codify/ui/open_folder.svg", SVG_OPEN_FOLDER),
        UiIcon::PreserveCase => ("bytes://codify/ui/preserve_case.svg", SVG_PRESERVE_CASE),
        UiIcon::Preview => ("bytes://codify/ui/preview.svg", SVG_PREVIEW),
        UiIcon::Refresh => ("bytes://codify/ui/refresh.svg", SVG_REFRESH),
        UiIcon::Regex => ("bytes://codify/ui/regex.svg", SVG_REGEX),
        UiIcon::Replace => ("bytes://codify/ui/replace.svg", SVG_REPLACE),
        UiIcon::ReplaceAll => ("bytes://codify/ui/replace_all.svg", SVG_REPLACE_ALL),
        UiIcon::Search => ("bytes://codify/ui/search.svg", SVG_SEARCH),
        UiIcon::SelectionSearch => ("bytes://codify/ui/selection_search.svg", SVG_SELECTION_SEARCH),
        UiIcon::Settings => ("bytes://codify/ui/settings.svg", SVG_SETTINGS),
        UiIcon::SpinnerTrack => ("bytes://codify/ui/spinner_track.svg", SVG_SPINNER_TRACK),
        UiIcon::SpinnerArc => ("bytes://codify/ui/spinner_arc.svg", SVG_SPINNER_ARC),
        UiIcon::WholeWord => ("bytes://codify/ui/whole_word.svg", SVG_WHOLE_WORD),
        UiIcon::WindowDot => ("bytes://codify/ui/window_dot.svg", SVG_WINDOW_DOT),
    }
}

pub fn ui_icon_image(icon: UiIcon, size: f32, tint: Color32) -> Image<'static> {
    let (uri, bytes) = ui_icon_asset(icon);
    Image::new(ImageSource::Bytes {
        uri: Cow::Borrowed(uri),
        bytes: Bytes::Static(bytes),
    })
    .tint(tint)
    .fit_to_exact_size(Vec2::splat(size))
}

pub fn ui_icon_image_rotated(
    icon: UiIcon,
    size: f32,
    tint: Color32,
    angle_rad: f32,
) -> Image<'static> {
    ui_icon_image(icon, size, tint).rotate(angle_rad, Vec2::splat(0.5))
}

pub fn paint_spinner(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    ui_icon_image(UiIcon::SpinnerTrack, size, palette().bg_spinner_track).paint_at(ui, rect);
    let angle =
        ((ui.input(|input| input.time) as f32) / SPINNER_PERIOD_SEC).fract() * TAU;
    ui_icon_image(UiIcon::SpinnerArc, size, palette().text_primary)
        .rotate(angle, Vec2::splat(0.5))
        .paint_at(ui, rect);
}
