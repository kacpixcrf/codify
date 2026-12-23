use std::time::Instant;

use crate::constants::editor::{FONT_SIZE_MODAL_HEADER, FONT_SIZE_SMALL, FONT_SIZE_UI};
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_MD, CORNER_RADIUS_SM, INLINE_INPUT_MIN_WIDTH, PALETTE_MAX_HEIGHT,
    PALETTE_MAX_WIDTH, PALETTE_ROW_HEIGHT, SPACING_LG, SPACING_MD, SPACING_SM, SPACING_XS,
    SPACING_XXS, STROKE_WIDTH_THIN, TITLEBAR_HEIGHT,
};
use crate::i18n::en::{
    GLOBAL_SEARCH_EMPTY, GLOBAL_SEARCH_NO_FOLDER, GLOBAL_SEARCH_PLACEHOLDER, GLOBAL_SEARCH_RUNNING,
    GLOBAL_SEARCH_TITLE, GLOBAL_SEARCH_TRUNCATED, TOOLTIP_MATCH_CASE,
};
use crate::state::modal::ActiveModal;
use crate::state::workspace::WorkspaceState;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::modals::ModalFrameState;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{modal_shadow, show_editor_scroll_area};
use egui::{
    Align, Align2, CornerRadius, FontId, Frame, Id, Key, Margin, Modifiers, Order, Pos2, Rect,
    ScrollArea, Sense, Stroke, TextEdit, Vec2,
};

pub fn show_global_search_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    frame: &ModalFrameState,
) {
    let area_id = Id::unique("codify_global_search_modal");
    let screen = ctx.content_rect();
    let max_width = (screen.width() - SPACING_MD * 2.0).max(PALETTE_MAX_WIDTH * 0.5);
    let width = PALETTE_MAX_WIDTH.min(max_width);
    let top_offset = (TITLEBAR_HEIGHT + SPACING_MD).min((screen.height() * 0.25).max(SPACING_MD));

    let mut close_modal = frame.backdrop_clicked;
    let mut jump_target: Option<(String, usize, usize)> = None;

    if frame.interactive {
        let (esc, down, up, enter) = ctx.input_mut(|input| {
            let esc = input.consume_key(Modifiers::NONE, Key::Escape);
            let down = input.consume_key(Modifiers::NONE, Key::ArrowDown);
            let up = input.consume_key(Modifiers::NONE, Key::ArrowUp);
            let enter = input.consume_key(Modifiers::NONE, Key::Enter);
            (esc, down, up, enter)
        });
        if esc {
            close_modal = true;
        }
        let matches_len = state.search.global_search_matches.len();
        if down && matches_len > 0 {
            state.search.global_search_selected =
                (state.search.global_search_selected + 1).min(matches_len - 1);
        } else if up && matches_len > 0 {
            state.search.global_search_selected =
                state.search.global_search_selected.saturating_sub(1);
        } else if enter
            && matches_len > 0
            && let Some(matched) = state
                .search
                .global_search_matches
                .get(state.search.global_search_selected)
        {
            jump_target = Some((
                matched.path.clone(),
                matched.line_1_based,
                matched.col_1_based,
            ));
        }
    }

    let area_resp = egui::Area::new(area_id)
        .order(Order::Foreground)
        .interactable(frame.interactive)
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, top_offset))
        .show(ctx, |ui| {
            ui.set_opacity(frame.fade);
            Frame::new()
                .fill(palette().bg_modal)
                .stroke(Stroke::new(STROKE_WIDTH_THIN, palette().bg_divider))
                .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
                .shadow(modal_shadow())
                .inner_margin(Margin::same(SPACING_SM as i8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = SPACING_SM;

                    ui.horizontal(|ui| {
                        let icon_rect = ui
                            .allocate_exact_size(Vec2::splat(ICON_SIZE_UI), Sense::hover())
                            .0;
                        ui_icon_image(UiIcon::Search, ICON_SIZE_UI, palette().text_secondary)
                            .paint_at(ui, icon_rect);
                        ui.label(
                            egui::RichText::new(GLOBAL_SEARCH_TITLE)
                                .size(FONT_SIZE_MODAL_HEADER)
                                .color(palette().text_bright),
                        );
                    });

                    let mut query_changed = false;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACING_XS;
                        let toggle_size = SPACING_LG;
                        let input_width = (ui.available_width() - toggle_size - SPACING_XS)
                            .max(INLINE_INPUT_MIN_WIDTH);
                        let input_id = Id::unique("codify_global_search_input");
                        let edit_resp = ui.add(
                            TextEdit::singleline(&mut state.search.global_search_query)
                                .id(input_id)
                                .desired_width(input_width)
                                .hint_text(GLOBAL_SEARCH_PLACEHOLDER)
                                .font(FontId::proportional(FONT_SIZE_UI))
                                .margin(Margin::symmetric(SPACING_SM as i8, SPACING_XS as i8)),
                        );
                        if frame.interactive
                            && (frame.just_opened || state.search.global_search_needs_focus)
                        {
                            edit_resp.request_focus();
                            state.search.global_search_needs_focus = false;
                        }
                        if edit_resp.changed() {
                            query_changed = true;
                        }

                        let (btn_rect, btn_resp) = ui
                            .allocate_exact_size(Vec2::splat(toggle_size), Sense::click());
                        let btn_resp = btn_resp.on_hover_text(TOOLTIP_MATCH_CASE);
                        let active = state.search.global_search_case_sensitive;
                        let bg = if active {
                            palette().bg_active_row
                        } else if frame.interactive && btn_resp.hovered() {
                            palette().bg_hover
                        } else {
                            palette().bg_button_secondary
                        };
                        ui.painter().rect_filled(
                            btn_rect,
                            CornerRadius::same(CORNER_RADIUS_SM),
                            bg,
                        );
                        let icon_rect = Rect::from_center_size(
                            btn_rect.center(),
                            Vec2::splat(ICON_SIZE_UI),
                        );
                        let tint = if active {
                            palette().text_accent
                        } else {
                            palette().text_secondary
                        };
                        ui_icon_image(UiIcon::MatchCase, ICON_SIZE_UI, tint)
                            .paint_at(ui, icon_rect);
                        if frame.interactive && btn_resp.clicked() {
                            state.search.global_search_case_sensitive = !active;
                            query_changed = true;
                        }
                    });

                    if query_changed {
                        state.search.global_search_selected = 0;
                        if state.search.global_search_query.is_empty() {
                            state.search.cancel_global_search();
                            state.search.global_search_matches.clear();
                            state.search.global_search_truncated = false;
                            state.search.global_search_dirty_at = None;
                        } else {
                            state.search.global_search_dirty_at = Some(Instant::now());
                        }
                    }

                    let max_list_h = (PALETTE_MAX_HEIGHT - TITLEBAR_HEIGHT * 2.0).min(
                        (screen.height() - top_offset - TITLEBAR_HEIGHT * 4.0)
                            .max(PALETTE_ROW_HEIGHT * 2.0),
                    );

                    if state.root_path().is_none() {
                        ui.label(
                            egui::RichText::new(GLOBAL_SEARCH_NO_FOLDER)
                                .size(FONT_SIZE_UI)
                                .color(palette().text_muted),
                        );
                    } else if state.search.global_search_running
                        || state.search.global_search_dirty_at.is_some()
                    {
                        ui.label(
                            egui::RichText::new(GLOBAL_SEARCH_RUNNING)
                                .size(FONT_SIZE_UI)
                                .color(palette().text_muted),
                        );
                    } else if state.search.global_search_query.is_empty() {
                        ui.label(
                            egui::RichText::new(GLOBAL_SEARCH_PLACEHOLDER)
                                .size(FONT_SIZE_SMALL)
                                .color(palette().text_muted),
                        );
                    } else if state.search.global_search_matches.is_empty() {
                        ui.label(
                            egui::RichText::new(GLOBAL_SEARCH_EMPTY)
                                .size(FONT_SIZE_UI)
                                .color(palette().text_muted),
                        );
                    } else {
                        show_editor_scroll_area(
                            ui,
                            ScrollArea::vertical()
                                .id_salt("codify_global_search_scroll")
                                .max_height(max_list_h)
                                .auto_shrink([false, true]),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let selected_idx = state.search.global_search_selected;
                                for (row_pos, matched) in
                                    state.search.global_search_matches.iter().enumerate()
                                {
                                    let is_selected = row_pos == selected_idx;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(
                                            ui.available_width(),
                                            PALETTE_ROW_HEIGHT,
                                        ),
                                        Sense::click(),
                                    );
                                    if is_selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(CORNER_RADIUS_SM),
                                            palette().bg_active_row,
                                        );
                                        if frame.interactive {
                                            resp.scroll_to_me(Some(Align::Center));
                                        }
                                    } else if frame.interactive && resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(CORNER_RADIUS_SM),
                                            palette().bg_hover,
                                        );
                                    }

                                    let clip = Rect::from_min_max(
                                        Pos2::new(rect.left() + SPACING_SM, rect.top()),
                                        Pos2::new(rect.right() - SPACING_SM, rect.bottom()),
                                    );
                                    let painter = ui.painter().with_clip_rect(clip);
                                    let header = format!(
                                        "{}:{}:{}",
                                        matched.rel_path,
                                        matched.line_1_based,
                                        matched.col_1_based
                                    );
                                    painter.text(
                                        Pos2::new(clip.left(), rect.top() + SPACING_XXS),
                                        Align2::LEFT_TOP,
                                        header,
                                        FontId::proportional(FONT_SIZE_SMALL),
                                        if is_selected {
                                            palette().text_accent
                                        } else {
                                            palette().text_secondary
                                        },
                                    );
                                    painter.text(
                                        Pos2::new(
                                            clip.left(),
                                            rect.top() + SPACING_XXS + FONT_SIZE_SMALL + SPACING_XXS,
                                        ),
                                        Align2::LEFT_TOP,
                                        matched.line_preview.trim(),
                                        FontId::monospace(FONT_SIZE_SMALL),
                                        if is_selected {
                                            palette().text_bright
                                        } else {
                                            palette().text_primary
                                        },
                                    );

                                    if frame.interactive && resp.hovered() {
                                        state.search.global_search_selected = row_pos;
                                    }
                                    if frame.interactive && resp.clicked() {
                                        jump_target = Some((
                                            matched.path.clone(),
                                            matched.line_1_based,
                                            matched.col_1_based,
                                        ));
                                    }
                                }
                            },
                        );

                        if state.search.global_search_truncated {
                            ui.label(
                                egui::RichText::new(GLOBAL_SEARCH_TRUNCATED)
                                    .size(FONT_SIZE_SMALL)
                                    .color(palette().text_muted),
                            );
                        }
                    }
                });
        });

    ctx.data_mut(|d| d.insert_temp(area_id.with("sized"), true));
    ctx.move_to_top(area_resp.response.layer_id);

    if let Some((path, line, col)) = jump_target {
        state.modal = ActiveModal::None;
        state.jump_to_file_line_col(&path, line, col);
    } else if close_modal && frame.interactive {
        state.modal = ActiveModal::None;
    }
}
