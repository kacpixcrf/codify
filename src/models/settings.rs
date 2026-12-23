use serde::{Deserialize, Serialize};

use crate::constants::editor::{
    FONT_SIZE_EDITOR, FONT_SIZE_EDITOR_MAX, FONT_SIZE_EDITOR_MIN, FONT_SIZE_UI, FONT_SIZE_UI_MAX,
    FONT_SIZE_UI_MIN, LINE_HEIGHT_FACTOR, LINE_HEIGHT_MAX, LINE_HEIGHT_MIN, TAB_SIZE,
    indent_unit_for_tab_size, normalize_tab_size,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SettingsCategory {
    #[default]
    General,
    Editor,
    Appearance,
    About,
}

impl SettingsCategory {
    pub const ALL: [Self; 4] = [Self::General, Self::Editor, Self::Appearance, Self::About];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKey {
    AutoSave,
    ShowWelcomeOnStartup,
    ShowToasts,
    EditorFontSize,
    LineHeightFactor,
    TabSize,
    AutoClosePairs,
    ShowLineNumbers,
    WordWrap,
    Theme,
    UiFontSize,
    SidebarWidth,
}

fn default_editor_font_size() -> f32 {
    FONT_SIZE_EDITOR
}

fn default_line_height_factor() -> f32 {
    LINE_HEIGHT_FACTOR
}

fn default_tab_size() -> usize {
    TAB_SIZE
}

fn default_true() -> bool {
    true
}

fn default_ui_font_size() -> f32 {
    FONT_SIZE_UI
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_editor_font_size")]
    pub editor_font_size: f32,
    #[serde(default = "default_line_height_factor")]
    pub line_height_factor: f32,
    #[serde(default = "default_tab_size")]
    pub tab_size: usize,
    #[serde(default = "default_true")]
    pub auto_close_pairs: bool,
    #[serde(default = "default_true")]
    pub show_line_numbers: bool,
    #[serde(default)]
    pub word_wrap: bool,
    #[serde(default = "default_true")]
    pub show_toasts: bool,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default = "default_ui_font_size")]
    pub ui_font_size: f32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            editor_font_size: FONT_SIZE_EDITOR,
            line_height_factor: LINE_HEIGHT_FACTOR,
            tab_size: TAB_SIZE,
            auto_close_pairs: true,
            show_line_numbers: true,
            word_wrap: false,
            show_toasts: true,
            theme: ThemeMode::Dark,
            ui_font_size: FONT_SIZE_UI,
        }
    }
}

impl AppSettings {
    pub fn sanitized(mut self) -> Self {
        self.editor_font_size = self
            .editor_font_size
            .clamp(FONT_SIZE_EDITOR_MIN, FONT_SIZE_EDITOR_MAX);
        self.line_height_factor = self
            .line_height_factor
            .clamp(LINE_HEIGHT_MIN, LINE_HEIGHT_MAX);
        self.tab_size = normalize_tab_size(self.tab_size);
        self.ui_font_size = self.ui_font_size.clamp(FONT_SIZE_UI_MIN, FONT_SIZE_UI_MAX);
        self
    }

    pub fn indent_unit(&self) -> &'static str {
        indent_unit_for_tab_size(self.tab_size)
    }
}
