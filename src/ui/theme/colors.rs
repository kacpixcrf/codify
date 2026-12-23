use std::sync::atomic::{AtomicBool, Ordering};

use crate::models::settings::ThemeMode;
use egui::Color32;

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let pr = ((r as u16 * a as u16 + 127) / 255) as u8;
    let pg = ((g as u16 * a as u16 + 127) / 255) as u8;
    let pb = ((b as u16 * a as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(pr, pg, pb, a)
}

pub fn blend_opaque(base: Color32, overlay: Color32) -> Color32 {
    let inv_alpha = 255u16.saturating_sub(overlay.a() as u16);
    let r = (overlay.r() as u16 + (base.r() as u16 * inv_alpha + 127) / 255).min(255) as u8;
    let g = (overlay.g() as u16 + (base.g() as u16 * inv_alpha + 127) / 255).min(255) as u8;
    let b = (overlay.b() as u16 + (base.b() as u16 * inv_alpha + 127) / 255).min(255) as u8;
    Color32::from_rgb(r, g, b)
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg_app: Color32,
    pub bg_sidebar: Color32,
    pub bg_titlebar: Color32,
    pub bg_editor: Color32,
    pub bg_tab_bar: Color32,
    pub bg_tab_active: Color32,
    pub bg_tab_inactive: Color32,
    pub bg_tab_hover: Color32,
    pub bg_hover: Color32,
    pub bg_active_row: Color32,
    pub bg_menu: Color32,
    pub bg_modal: Color32,
    pub bg_input: Color32,
    pub bg_input_focus: Color32,
    pub bg_divider: Color32,
    pub bg_modal_backdrop: Color32,
    pub bg_button_secondary: Color32,
    pub bg_button_focus: Color32,
    pub bg_button_secondary_hover: Color32,
    pub window_btn_close: Color32,
    pub window_btn_close_hover: Color32,
    pub window_btn_minimize: Color32,
    pub window_btn_minimize_hover: Color32,
    pub window_btn_maximize: Color32,
    pub window_btn_maximize_hover: Color32,
    pub bg_resize_hover: Color32,
    pub bg_resize_active: Color32,
    pub bg_spinner_track: Color32,
    pub text_primary: Color32,
    pub text_bright: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_accent: Color32,
    pub dirty_indicator: Color32,
    pub error_text: Color32,
    pub editor_selection: Color32,
    pub editor_active_line: Color32,
    pub editor_gutter_text: Color32,
    pub editor_gutter_active: Color32,
    pub bracket_match_bg: Color32,
    pub search_match_bg: Color32,
    pub search_match_selected_bg: Color32,
    pub scrollbar_thumb: Color32,
    pub scrollbar_thumb_hover: Color32,
    pub shadow_menu_color: Color32,
    pub shadow_modal_color: Color32,
    pub syntax_comment: Color32,
    pub syntax_keyword: Color32,
    pub syntax_function: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_variable: Color32,
    pub syntax_type: Color32,
    pub syntax_operator: Color32,
    pub syntax_tag: Color32,
    pub syntax_invalid: Color32,
}

impl ThemePalette {
    pub fn solid_divider(&self) -> Color32 {
        blend_opaque(self.bg_sidebar, self.bg_divider)
    }
}

pub const DARK_PALETTE: ThemePalette = ThemePalette {
    bg_app: Color32::from_rgb(0x16, 0x16, 0x16),
    bg_sidebar: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    bg_titlebar: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    bg_editor: Color32::from_rgb(0x12, 0x12, 0x12),
    bg_tab_bar: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    bg_tab_active: Color32::from_rgb(0x12, 0x12, 0x12),
    bg_tab_inactive: Color32::from_rgb(0x1a, 0x1a, 0x1a),
    bg_tab_hover: Color32::from_rgb(0x24, 0x24, 0x24),
    bg_hover: Color32::from_rgb(0x28, 0x28, 0x28),
    bg_active_row: Color32::from_rgb(0x32, 0x32, 0x32),
    bg_menu: Color32::from_rgb(0x20, 0x20, 0x20),
    bg_modal: Color32::from_rgb(0x20, 0x20, 0x20),
    bg_input: Color32::from_rgb(0x10, 0x10, 0x10),
    bg_input_focus: Color32::from_rgb(0x0d, 0x0d, 0x0d),
    bg_divider: rgba(255, 255, 255, 20),
    bg_modal_backdrop: rgba(0, 0, 0, 140),
    bg_button_secondary: Color32::from_rgb(0x2a, 0x2a, 0x2a),
    bg_button_focus: Color32::from_rgb(0x36, 0x36, 0x36),
    bg_button_secondary_hover: Color32::from_rgb(0x3e, 0x3e, 0x3e),
    window_btn_close: Color32::from_rgb(0xff, 0x5f, 0x57),
    window_btn_close_hover: Color32::from_rgb(0xff, 0x84, 0x7d),
    window_btn_minimize: Color32::from_rgb(0xfe, 0xbc, 0x2e),
    window_btn_minimize_hover: Color32::from_rgb(0xff, 0xd0, 0x66),
    window_btn_maximize: Color32::from_rgb(0x28, 0xc8, 0x40),
    window_btn_maximize_hover: Color32::from_rgb(0x56, 0xdb, 0x69),
    bg_resize_hover: Color32::from_rgb(0x3e, 0x3e, 0x3e),
    bg_resize_active: Color32::from_rgb(0x52, 0x52, 0x52),
    bg_spinner_track: Color32::from_rgb(0x2a, 0x2a, 0x2a),
    text_primary: Color32::from_rgb(0xcc, 0xcc, 0xcc),
    text_bright: Color32::from_rgb(0xe6, 0xe6, 0xe6),
    text_secondary: Color32::from_rgb(0x9d, 0x9d, 0x9d),
    text_muted: Color32::from_rgb(0x6e, 0x6e, 0x6e),
    text_accent: Color32::from_rgb(0x4d, 0xaa, 0xfc),
    dirty_indicator: Color32::from_rgb(0xe2, 0xc0, 0x8d),
    error_text: Color32::from_rgb(0xf4, 0x87, 0x71),
    editor_selection: Color32::from_rgb(0x26, 0x4f, 0x78),
    editor_active_line: rgba(255, 255, 255, 10),
    editor_gutter_text: Color32::from_rgb(0x6e, 0x76, 0x81),
    editor_gutter_active: Color32::from_rgb(0xc9, 0xd1, 0xd9),
    bracket_match_bg: rgba(255, 255, 255, 31),
    search_match_bg: rgba(234, 92, 0, 84),
    search_match_selected_bg: rgba(234, 92, 0, 153),
    scrollbar_thumb: rgba(121, 121, 121, 89),
    scrollbar_thumb_hover: rgba(145, 145, 145, 153),
    shadow_menu_color: rgba(0, 0, 0, 128),
    shadow_modal_color: rgba(0, 0, 0, 153),
    syntax_comment: Color32::from_rgb(0x6a, 0x99, 0x55),
    syntax_keyword: Color32::from_rgb(0xc5, 0x86, 0xc0),
    syntax_function: Color32::from_rgb(0xdc, 0xdc, 0xaa),
    syntax_string: Color32::from_rgb(0xce, 0x91, 0x78),
    syntax_number: Color32::from_rgb(0xb5, 0xce, 0xa8),
    syntax_variable: Color32::from_rgb(0x9c, 0xdc, 0xfe),
    syntax_type: Color32::from_rgb(0x4e, 0xc9, 0xb0),
    syntax_operator: Color32::from_rgb(0xd4, 0xd4, 0xd4),
    syntax_tag: Color32::from_rgb(0x56, 0x9c, 0xd6),
    syntax_invalid: Color32::from_rgb(0xf4, 0x47, 0x47),
};

pub const LIGHT_PALETTE: ThemePalette = ThemePalette {
    bg_app: Color32::from_rgb(0xf2, 0xf2, 0xf2),
    bg_sidebar: Color32::from_rgb(0xea, 0xea, 0xea),
    bg_titlebar: Color32::from_rgb(0xea, 0xea, 0xea),
    bg_editor: Color32::from_rgb(0xff, 0xff, 0xff),
    bg_tab_bar: Color32::from_rgb(0xea, 0xea, 0xea),
    bg_tab_active: Color32::from_rgb(0xff, 0xff, 0xff),
    bg_tab_inactive: Color32::from_rgb(0xea, 0xea, 0xea),
    bg_tab_hover: Color32::from_rgb(0xe0, 0xe0, 0xe0),
    bg_hover: Color32::from_rgb(0xe2, 0xe2, 0xe2),
    bg_active_row: Color32::from_rgb(0xd4, 0xd4, 0xd4),
    bg_menu: Color32::from_rgb(0xf8, 0xf8, 0xf8),
    bg_modal: Color32::from_rgb(0xf8, 0xf8, 0xf8),
    bg_input: Color32::from_rgb(0xff, 0xff, 0xff),
    bg_input_focus: Color32::from_rgb(0xf6, 0xf6, 0xf6),
    bg_divider: rgba(0, 0, 0, 24),
    bg_modal_backdrop: rgba(0, 0, 0, 96),
    bg_button_secondary: Color32::from_rgb(0xe6, 0xe6, 0xe6),
    bg_button_focus: Color32::from_rgb(0xcf, 0xe0, 0xf5),
    bg_button_secondary_hover: Color32::from_rgb(0xd6, 0xd6, 0xd6),
    window_btn_close: Color32::from_rgb(0xff, 0x5f, 0x57),
    window_btn_close_hover: Color32::from_rgb(0xd9, 0x40, 0x38),
    window_btn_minimize: Color32::from_rgb(0xfe, 0xbc, 0x2e),
    window_btn_minimize_hover: Color32::from_rgb(0xd9, 0x9a, 0x12),
    window_btn_maximize: Color32::from_rgb(0x28, 0xc8, 0x40),
    window_btn_maximize_hover: Color32::from_rgb(0x1a, 0xa3, 0x2e),
    bg_resize_hover: Color32::from_rgb(0xc0, 0xc0, 0xc0),
    bg_resize_active: Color32::from_rgb(0x9a, 0x9a, 0x9a),
    bg_spinner_track: Color32::from_rgb(0xd6, 0xd6, 0xd6),
    text_primary: Color32::from_rgb(0x24, 0x29, 0x2f),
    text_bright: Color32::from_rgb(0x11, 0x14, 0x18),
    text_secondary: Color32::from_rgb(0x57, 0x60, 0x6a),
    text_muted: Color32::from_rgb(0x8c, 0x95, 0x9f),
    text_accent: Color32::from_rgb(0x00, 0x66, 0xcc),
    dirty_indicator: Color32::from_rgb(0x9a, 0x67, 0x00),
    error_text: Color32::from_rgb(0xcf, 0x22, 0x2e),
    editor_selection: Color32::from_rgb(0xad, 0xd6, 0xff),
    editor_active_line: rgba(0, 0, 0, 10),
    editor_gutter_text: Color32::from_rgb(0x6e, 0x77, 0x81),
    editor_gutter_active: Color32::from_rgb(0x24, 0x29, 0x2f),
    bracket_match_bg: rgba(0, 0, 0, 24),
    search_match_bg: rgba(234, 92, 0, 56),
    search_match_selected_bg: rgba(234, 92, 0, 112),
    scrollbar_thumb: rgba(100, 100, 100, 72),
    scrollbar_thumb_hover: rgba(80, 80, 80, 128),
    shadow_menu_color: rgba(0, 0, 0, 48),
    shadow_modal_color: rgba(0, 0, 0, 72),
    syntax_comment: Color32::from_rgb(0x00, 0x80, 0x00),
    syntax_keyword: Color32::from_rgb(0xaf, 0x00, 0xdb),
    syntax_function: Color32::from_rgb(0x79, 0x5e, 0x26),
    syntax_string: Color32::from_rgb(0xa3, 0x15, 0x15),
    syntax_number: Color32::from_rgb(0x09, 0x86, 0x58),
    syntax_variable: Color32::from_rgb(0x00, 0x10, 0x80),
    syntax_type: Color32::from_rgb(0x26, 0x7f, 0x99),
    syntax_operator: Color32::from_rgb(0x24, 0x29, 0x2f),
    syntax_tag: Color32::from_rgb(0x00, 0x00, 0xff),
    syntax_invalid: Color32::from_rgb(0xcd, 0x31, 0x31),
};

static IS_LIGHT_MODE: AtomicBool = AtomicBool::new(false);

pub fn set_theme_mode(mode: ThemeMode) {
    IS_LIGHT_MODE.store(mode == ThemeMode::Light, Ordering::Relaxed);
}

pub fn palette() -> &'static ThemePalette {
    if IS_LIGHT_MODE.load(Ordering::Relaxed) {
        &LIGHT_PALETTE
    } else {
        &DARK_PALETTE
    }
}

pub fn is_light_mode() -> bool {
    IS_LIGHT_MODE.load(Ordering::Relaxed)
}

pub const ICON_JS: Color32 = Color32::from_rgb(0xcb, 0xcb, 0x41);
pub const ICON_TS: Color32 = Color32::from_rgb(0x51, 0x9a, 0xba);
pub const ICON_JSON: Color32 = Color32::from_rgb(0xcb, 0xcb, 0x41);
pub const ICON_HTML: Color32 = Color32::from_rgb(0xe3, 0x79, 0x33);
pub const ICON_CSS: Color32 = Color32::from_rgb(0x51, 0x9a, 0xba);
pub const ICON_SCSS: Color32 = Color32::from_rgb(0xcc, 0x66, 0x99);
pub const ICON_XML: Color32 = Color32::from_rgb(0xe3, 0x79, 0x33);
pub const ICON_SVG: Color32 = Color32::from_rgb(0xff, 0xb1, 0x3b);
pub const ICON_MARKDOWN: Color32 = Color32::from_rgb(0x51, 0x9a, 0xba);
pub const ICON_YAML: Color32 = Color32::from_rgb(0xa0, 0x74, 0xc4);
pub const ICON_TOML: Color32 = Color32::from_rgb(0x9c, 0x42, 0x21);
pub const ICON_SHELL: Color32 = Color32::from_rgb(0x89, 0xe0, 0x51);
pub const ICON_ENV: Color32 = Color32::from_rgb(0xec, 0xd5, 0x3f);
pub const ICON_DOCKER: Color32 = Color32::from_rgb(0x24, 0x96, 0xed);
pub const ICON_GIT: Color32 = Color32::from_rgb(0xf0, 0x50, 0x32);
pub const ICON_PYTHON: Color32 = Color32::from_rgb(0x4b, 0x8b, 0xbe);
pub const ICON_RUST: Color32 = Color32::from_rgb(0xde, 0xa5, 0x84);
pub const ICON_C: Color32 = Color32::from_rgb(0x51, 0x9a, 0xba);
pub const ICON_CPP: Color32 = Color32::from_rgb(0x51, 0x9a, 0xba);
pub const ICON_PHP: Color32 = Color32::from_rgb(0x77, 0x7b, 0xb4);
pub const ICON_SQL: Color32 = Color32::from_rgb(0xf2, 0x91, 0x11);
pub const ICON_GO: Color32 = Color32::from_rgb(0x00, 0xad, 0xd8);
pub const ICON_JAVA: Color32 = Color32::from_rgb(0xcc, 0x3e, 0x44);
pub const ICON_CSHARP: Color32 = Color32::from_rgb(0x9b, 0x4f, 0x96);
pub const ICON_GENERIC: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_divider_is_opaque_in_dark_and_light_palettes() {
        let dark = DARK_PALETTE.solid_divider();
        let light = LIGHT_PALETTE.solid_divider();
        assert_eq!(dark.a(), 255);
        assert_eq!(light.a(), 255);
        assert_eq!(
            dark,
            blend_opaque(DARK_PALETTE.bg_sidebar, DARK_PALETTE.bg_divider)
        );
        assert_eq!(
            light,
            blend_opaque(LIGHT_PALETTE.bg_sidebar, LIGHT_PALETTE.bg_divider)
        );
        assert_ne!(dark, DARK_PALETTE.bg_sidebar);
        assert_ne!(light, LIGHT_PALETTE.bg_sidebar);
    }
}
