use std::path::Path;

use crate::constants::editor::{FONT_SIZE_MODAL_HEADER, FONT_SIZE_SMALL, FONT_SIZE_UI};
use crate::constants::icons::{ICON_SIZE_FILE, ICON_SIZE_UI};
use crate::constants::layout::{
    CORNER_RADIUS_MD, CORNER_RADIUS_SM, PALETTE_MAX_HEIGHT, PALETTE_MAX_WIDTH, PALETTE_ROW_HEIGHT,
    SPACING_MD, SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN, TITLEBAR_HEIGHT,
};
use crate::i18n::en::{
    QUICK_OPEN_EMPTY, QUICK_OPEN_LOADING, QUICK_OPEN_NO_FOLDER, QUICK_OPEN_PLACEHOLDER,
    QUICK_OPEN_TITLE,
};
use crate::services::workspace_search::filter_quick_open_entries;
use crate::state::modal::ActiveModal;
use crate::state::workspace::WorkspaceState;
use crate::ui::icons::files::file_icon_image;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::modals::ModalFrameState;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{modal_shadow, show_editor_scroll_area};
use crate::utils::file_language::detect_file_icon_kind;
use egui::{
    Align, Align2, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Modifiers, Order, Rect,
    ScrollArea, Sense, Stroke, TextEdit, Vec2,
};

pub fn show_quick_open_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    frame: &ModalFrameState,
) {
    let area_id = Id::unique("codify_quick_open_modal");
    let screen = ctx.content_rect();
    let max_width = (screen.width() - SPACING_MD * 2.0).max(PALETTE_MAX_WIDTH * 0.5);
    let width = PALETTE_MAX_WIDTH.min(max_width);
    let top_offset = (TITLEBAR_HEIGHT + SPACING_MD).min((screen.height() * 0.25).max(SPACING_MD));

    let mut close_modal = frame.backdrop_clicked;
    let mut open_path: Option<String> = None;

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
        let filtered_len = state.search.quick_open_filtered.len();
        if down && filtered_len > 0 {
            state.search.quick_open_selected =
                (state.search.quick_open_selected + 1).min(filtered_len - 1);
        } else if up && filtered_len > 0 {
            state.search.quick_open_selected = state.search.quick_open_selected.saturating_sub(1);
        } else if enter
            && filtered_len > 0
            && let Some(&entry_idx) = state
                .search
                .quick_open_filtered
                .get(state.search.quick_open_selected)
            && let Some(entry) = state.search.quick_open_entries.get(entry_idx)
        {
            open_path = Some(entry.path.clone());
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
                            egui::RichText::new(QUICK_OPEN_TITLE)
                                .size(FONT_SIZE_MODAL_HEADER)
                                .color(palette().text_bright),
                        );
                    });

                    let input_id = Id::unique("codify_quick_open_input");
                    let edit_resp = ui.add(
                        TextEdit::singleline(&mut state.search.quick_open_query)
                            .id(input_id)
                            .desired_width(f32::INFINITY)
                            .hint_text(QUICK_OPEN_PLACEHOLDER)
                            .font(FontId::proportional(FONT_SIZE_UI))
                            .margin(Margin::symmetric(SPACING_SM as i8, SPACING_XS as i8)),
                    );
                    if frame.interactive && (frame.just_opened || state.search.quick_open_needs_focus)
                    {
                        edit_resp.request_focus();
                        state.search.quick_open_needs_focus = false;
                    }
                    if edit_resp.changed() {
                        state.search.quick_open_filtered = filter_quick_open_entries(
                            &state.search.quick_open_entries,
                            &state.search.quick_open_query,
                        );
                        state.search.quick_open_selected = 0;
                    }

                    let max_list_h = (PALETTE_MAX_HEIGHT - TITLEBAR_HEIGHT * 2.0)
                        .min((screen.height() - top_offset - TITLEBAR_HEIGHT * 4.0).max(PALETTE_ROW_HEIGHT * 2.0));

                    if state.root_path().is_none() {
                        ui.label(
                            egui::RichText::new(QUICK_OPEN_NO_FOLDER)
                                .size(FONT_SIZE_UI)
                                .color(palette().text_muted),
                        );
                    } else if state.search.quick_open_indexing
                        && state.search.quick_open_entries.is_empty()
                    {
                        ui.label(
                            egui::RichText::new(QUICK_OPEN_LOADING)
                                .size(FONT_SIZE_UI)
                                .color(palette().text_muted),
                        );
                    } else if state.search.quick_open_filtered.is_empty() {
                        ui.label(
                            egui::RichText::new(QUICK_OPEN_EMPTY)
                                .size(FONT_SIZE_UI)
                                .color(palette().text_muted),
                        );
                    } else {
                        show_editor_scroll_area(
                            ui,
                            ScrollArea::vertical()
                                .id_salt("codify_quick_open_scroll")
                                .max_height(max_list_h)
                                .auto_shrink([false, true]),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let selected_idx = state.search.quick_open_selected;
                                for (row_pos, &entry_idx) in state
                                    .search
                                    .quick_open_filtered
                                    .iter()
                                    .take(256)
                                    .enumerate()
                                {
                                    let Some(entry) =
                                        state.search.quick_open_entries.get(entry_idx)
                                    else {
                                        continue;
                                    };
                                    let is_selected = row_pos == selected_idx;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), PALETTE_ROW_HEIGHT),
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

                                    let icon_rect = Rect::from_center_size(
                                        egui::Pos2::new(
                                            rect.left() + SPACING_SM + ICON_SIZE_FILE * 0.5,
                                            rect.center().y,
                                        ),
                                        Vec2::splat(ICON_SIZE_FILE),
                                    );
                                    file_icon_image(
                                        detect_file_icon_kind(&entry.name),
                                        ICON_SIZE_FILE,
                                    )
                                    .paint_at(ui, icon_rect);

                                    let parent_rel = Path::new(&entry.rel_path)
                                        .parent()
                                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                                        .unwrap_or_default();
                                    let name_color = if is_selected {
                                        palette().text_bright
                                    } else {
                                        palette().text_primary
                                    };
                                    let name_pos = egui::Pos2::new(
                                        icon_rect.right() + SPACING_SM,
                                        rect.center().y - FONT_SIZE_UI * 0.5,
                                    );
                                    let name_galley = ui.painter().layout_no_wrap(
                                        entry.name.clone(),
                                        FontId::proportional(FONT_SIZE_UI),
                                        name_color,
                                    );
                                    let name_width = name_galley.size().x;
                                    ui.painter().galley(name_pos, name_galley, name_color);

                                    if !parent_rel.is_empty() && parent_rel != "." {
                                        let dir_x = name_pos.x + name_width + SPACING_SM;
                                        let avail = (rect.right() - SPACING_SM - dir_x).max(0.0);
                                        if avail > SPACING_MD {
                                            let dir_galley = ui.painter().layout_no_wrap(
                                                parent_rel,
                                                FontId::proportional(FONT_SIZE_SMALL),
                                                palette().text_muted,
                                            );
                                            let dir_pos = egui::Pos2::new(
                                                dir_x,
                                                rect.center().y - dir_galley.size().y * 0.5,
                                            );
                                            ui.painter().with_clip_rect(Rect::from_min_max(
                                                egui::Pos2::new(dir_x, rect.top()),
                                                egui::Pos2::new(rect.right() - SPACING_SM, rect.bottom()),
                                            )).galley(dir_pos, dir_galley, palette().text_muted);
                                        }
                                    }

                                    if frame.interactive && resp.hovered() {
                                        state.search.quick_open_selected = row_pos;
                                    }
                                    if frame.interactive && resp.clicked() {
                                        open_path = Some(entry.path.clone());
                                    }
                                }
                            },
                        );
                    }

                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.set_height(0.0);
                    });
                });
        });

    ctx.data_mut(|d| d.insert_temp(area_id.with("sized"), true));
    ctx.move_to_top(area_resp.response.layer_id);

    if let Some(path) = open_path {
        state.modal = ActiveModal::None;
        state.open_file_path(&path, true);
    } else if close_modal && frame.interactive {
        state.modal = ActiveModal::None;
    }
}
