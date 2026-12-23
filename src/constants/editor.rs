pub const INDENT_UNIT: &str = "  ";
pub const INDENT_UNIT_LARGE: &str = "    ";
pub const TAB_SIZE: usize = 2;
pub const TAB_SIZE_LARGE: usize = 4;

pub fn normalize_tab_size(tab_size: usize) -> usize {
    if tab_size >= TAB_SIZE_LARGE {
        TAB_SIZE_LARGE
    } else {
        TAB_SIZE
    }
}

pub fn indent_unit_for_tab_size(tab_size: usize) -> &'static str {
    if tab_size >= TAB_SIZE_LARGE {
        INDENT_UNIT_LARGE
    } else {
        INDENT_UNIT
    }
}
pub const MAX_BRACKET_SCAN: usize = 8192;
pub const FONT_SIZE_UI: f32 = 13.0;
pub const FONT_SIZE_UI_MIN: f32 = 10.0;
pub const FONT_SIZE_UI_MAX: f32 = 20.0;
pub const FONT_SIZE_UI_STEP: f32 = 0.5;
pub const FONT_SIZE_SMALL: f32 = 12.0;
pub const FONT_SIZE_EDITOR: f32 = 13.5;
pub const FONT_SIZE_EDITOR_MIN: f32 = 8.0;
pub const FONT_SIZE_EDITOR_MAX: f32 = 32.0;
pub const FONT_SIZE_EDITOR_STEP: f32 = 0.5;
pub const FONT_SIZE_TITLE: f32 = 28.0;
pub const FONT_SIZE_H2: f32 = 18.0;
pub const FONT_SIZE_MODAL_HEADER: f32 = 15.0;
pub const LINE_HEIGHT_FACTOR: f32 = 1.55;
pub const LINE_HEIGHT_MIN: f32 = 1.0;
pub const LINE_HEIGHT_MAX: f32 = 2.5;
pub const LINE_HEIGHT_STEP: f32 = 0.05;
pub const SCROLL_WHEEL_LINE_PX: f32 = 32.0;
pub const SCROLL_WHEEL_PAGE_PX: f32 = 256.0;
pub const GUTTER_MIN_WIDTH: f32 = 64.0;
pub const UNDO_HISTORY_LIMIT: usize = 1024;
pub const UNDO_COALESCE_MS: u128 = 512;
pub const EDIT_HISTORY_LIMIT: usize = 64;
pub const HIGHLIGHT_CHECKPOINT_STRIDE: usize = 64;
pub const LINE_GALLEY_CACHE_SLOTS: usize = 512;
pub const WELCOME_RESOURCE_URI: &str = "codify://welcome";
pub const WELCOME_ACTION_NEW_FILE: &str = "codify:new-file";
pub const WELCOME_ACTION_OPEN_FILE: &str = "codify:open-file";
pub const WELCOME_ACTION_OPEN_FOLDER: &str = "codify:open-folder";
