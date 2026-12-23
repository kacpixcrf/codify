use crate::constants::editor::FONT_SIZE_SMALL;
use crate::constants::layout::{
    CORNER_RADIUS_SM, SPACING_SM, SPACING_XS, STATUS_BAR_HEIGHT, STROKE_WIDTH_THIN,
};
use crate::editor::buffer::LineEnding;
use crate::i18n::en::{
    STATUS_COL_PREFIX, STATUS_CURSORS_SUFFIX, STATUS_ENCODING_UTF8, STATUS_EOL_CRLF, STATUS_EOL_LF,
    STATUS_LINE_PREFIX, STATUS_SELECTED_SUFFIX, STATUS_SPACES_PREFIX, STATUS_TOOLTIP_GO_TO_LINE,
    STATUS_TOOLTIP_TOGGLE_EOL, STATUS_TOOLTIP_TOGGLE_TAB_SIZE, STATUS_TOOLTIP_TOGGLE_WRAP,
    STATUS_WRAP_ON,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::window_corner_radius;
use crate::utils::file_language::language_display_name;
use egui::{
    Align, CornerRadius, FontId, Layout, Pos2, Rect, Sense, UiBuilder, Vec2,
};

pub fn show_status_bar(
    ui: &mut egui::Ui,
    state: &WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let Some(tab) = state.tabs.active_tab() else {
        return;
    };
    if tab.is_welcome() || tab.is_binary {
        return;
    }

    let bottom_right_radius = window_corner_radius(state.is_maximized);
    let (bar_rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), STATUS_BAR_HEIGHT),
        Sense::hover(),
    );
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 0,
            se: bottom_right_radius,
        },
        palette().bg_tab_bar,
    );
    ui.painter().line_segment(
        [
            Pos2::new(bar_rect.left(), bar_rect.top()),
            Pos2::new(bar_rect.right(), bar_rect.top()),
        ],
        egui::Stroke::new(STROKE_WIDTH_THIN, palette().bg_divider),
    );

    let (line_idx, col_idx) = tab.buffer.cursor_line_col();
    let cursor_count = tab.buffer.cursor_count();
    let selected_chars = tab.buffer.total_selected_chars();
    let line_ending_label = match tab.buffer.line_ending() {
        LineEnding::Lf => STATUS_EOL_LF,
        LineEnding::CrLf => STATUS_EOL_CRLF,
    };
    let spaces_label = format!("{STATUS_SPACES_PREFIX} {}", state.settings.tab_size);
    let language_label = language_display_name(tab.language);
    let wrap_enabled = state.settings.word_wrap;
    let overlay_blocked = state.modal.is_open() || state.menus.is_any_open();

    let inner_rect = Rect::from_min_max(
        Pos2::new(bar_rect.left() + SPACING_SM, bar_rect.top()),
        Pos2::new(bar_rect.right() - SPACING_SM, bar_rect.bottom()),
    );
    let mut bar_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    bar_ui.spacing_mut().item_spacing.x = SPACING_XS;

    let pos_label = format!(
        "{STATUS_LINE_PREFIX} {}, {STATUS_COL_PREFIX} {}",
        line_idx + 1,
        col_idx + 1
    );
    if status_button(
        &mut bar_ui,
        &pos_label,
        false,
        !overlay_blocked,
        Some(STATUS_TOOLTIP_GO_TO_LINE),
    )
    .clicked()
    {
        actions.push(UiAction::OpenGoToLine);
    }

    if selected_chars > 0 {
        let sel_label = format!("({selected_chars} {STATUS_SELECTED_SUFFIX})");
        status_label(&mut bar_ui, &sel_label);
    }
    if cursor_count > 1 {
        let cur_label = format!("({cursor_count} {STATUS_CURSORS_SUFFIX})");
        status_label(&mut bar_ui, &cur_label);
    }

    bar_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = SPACING_XS;
        status_label(ui, language_label);

        if status_button(
            ui,
            STATUS_WRAP_ON,
            wrap_enabled,
            !overlay_blocked,
            Some(STATUS_TOOLTIP_TOGGLE_WRAP),
        )
        .clicked()
        {
            actions.push(UiAction::ToggleWordWrap);
        }

        if status_button(
            ui,
            line_ending_label,
            false,
            !overlay_blocked,
            Some(STATUS_TOOLTIP_TOGGLE_EOL),
        )
        .clicked()
        {
            actions.push(UiAction::ToggleLineEnding);
        }

        status_label(ui, STATUS_ENCODING_UTF8);

        if status_button(
            ui,
            &spaces_label,
            false,
            !overlay_blocked,
            Some(STATUS_TOOLTIP_TOGGLE_TAB_SIZE),
        )
        .clicked()
        {
            actions.push(UiAction::ToggleTabSize);
        }
    });
}

fn status_label(ui: &mut egui::Ui, text: &str) {
    let font = FontId::proportional(FONT_SIZE_SMALL);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, palette().text_secondary);
    let width = galley.size().x + SPACING_SM;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, STATUS_BAR_HEIGHT), Sense::hover());
    let text_pos = Pos2::new(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, palette().text_secondary);
}

fn status_button(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    interactive: bool,
    tooltip: Option<&str>,
) -> egui::Response {
    let font = FontId::proportional(FONT_SIZE_SMALL);
    let fg = if active {
        palette().text_accent
    } else {
        palette().text_secondary
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let width = galley.size().x + SPACING_SM;
    let sense = if interactive {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(
        Vec2::new(width, STATUS_BAR_HEIGHT - SPACING_SM),
        sense,
    );
    if let Some(tip) = tooltip {
        resp = resp.on_hover_text(tip);
    }
    if interactive && resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_hover,
        );
    }
    let final_fg = if interactive && resp.hovered() && !active {
        palette().text_bright
    } else {
        fg
    };
    let text_pos = Pos2::new(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, final_fg);
    resp
}
