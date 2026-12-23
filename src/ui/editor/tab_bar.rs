use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::icons::{ICON_SIZE_DOT, ICON_SIZE_FILE, ICON_SIZE_UI};
use crate::constants::layout::{
    CORNER_RADIUS_SM, SPACING_MD, SPACING_SM, SPACING_XS, TAB_MAX_WIDTH, TAB_MIN_WIDTH,
    TABBAR_HEIGHT,
};
use crate::i18n::en::{TOOLTIP_CLOSE_TAB, TOOLTIP_TOGGLE_MARKDOWN_PREVIEW};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::icons::files::file_icon_image;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::show_editor_scroll_area;
use crate::utils::fade::animate_hover_fade;
use egui::{
    Align, CornerRadius, FontId, Layout, PointerButton, Pos2, Rect, ScrollArea, Sense, UiBuilder,
    Vec2,
};

pub fn show_tab_bar(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let full_rect = ui
        .allocate_exact_size(Vec2::new(ui.available_width(), TABBAR_HEIGHT), Sense::hover())
        .0;
    ui.painter().rect_filled(full_rect, 0.0, palette().bg_tab_bar);

    let show_md_toggle = state
        .tabs
        .active_tab()
        .is_some_and(|tab| !tab.is_welcome() && tab.is_markdown());

    let right_slot_width = if show_md_toggle { TABBAR_HEIGHT } else { 0.0 };

    let strip_rect = Rect::from_min_max(
        full_rect.min,
        Pos2::new(
            (full_rect.right() - right_slot_width).max(full_rect.left()),
            full_rect.bottom(),
        ),
    );

    let overlay_blocked = state.modal.is_open() || state.menus.is_any_open();

    let mut activate_idx: Option<usize> = None;
    let mut pin_idx: Option<usize> = None;
    let mut close_idx: Option<usize> = None;
    let mut drag_started_idx: Option<(usize, f32)> = None;
    let mut tab_centers: Vec<f32> = Vec::with_capacity(state.tabs.tabs.len());

    let mut strip_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(strip_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    strip_ui.spacing_mut().item_spacing = Vec2::ZERO;
    show_editor_scroll_area(
        &mut strip_ui,
        ScrollArea::horizontal()
            .id_salt("codify_tabbar_scroll")
            .max_width(strip_rect.width())
            .max_height(TABBAR_HEIGHT)
            .min_scrolled_height(TABBAR_HEIGHT)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .auto_shrink([false, false]),
        |ui| {
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let font = FontId::proportional(FONT_SIZE_UI);
                for (idx, tab) in state.tabs.tabs.iter().enumerate() {
                                    let is_active = state.tabs.active_index == Some(idx);
                                    let is_dirty = tab.is_dirty();

                                    let title_galley = ui.painter().layout_no_wrap(
                                        tab.name.clone(),
                                        font.clone(),
                                        palette().text_primary,
                                    );
                                    let close_slot_w = ICON_SIZE_UI + SPACING_XS;
                                    let raw_width = SPACING_MD
                                        + ICON_SIZE_FILE
                                        + SPACING_SM
                                        + title_galley.size().x
                                        + SPACING_SM
                                        + close_slot_w
                                        + SPACING_SM;
                                    let tab_width = raw_width.clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH);

                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(tab_width, TABBAR_HEIGHT),
                                        Sense::click_and_drag(),
                                    );
                                    tab_centers.push(rect.center().x);

                                    let close_center = Pos2::new(
                                        rect.right() - SPACING_SM - ICON_SIZE_UI * 0.5,
                                        rect.center().y,
                                    );
                                    let close_hit_rect = Rect::from_center_size(
                                        close_center,
                                        Vec2::splat(ICON_SIZE_UI + SPACING_XS),
                                    );
                                    let close_resp = ui
                                        .interact(
                                            close_hit_rect,
                                            ui.scope_id().with(("tab_close", &tab.id)),
                                            Sense::click_and_drag(),
                                        )
                                        .on_hover_text(TOOLTIP_CLOSE_TAB);

                                    let tab_hovered =
                                        !overlay_blocked && (resp.hovered() || close_resp.hovered());
                                    let hover_fade = animate_hover_fade(
                                        ui.ctx(),
                                        ui.make_persistent_id(("tab_hover_fade", &tab.id)),
                                        tab_hovered && !is_active,
                                    );
                                    let bg = if is_active {
                                        palette().bg_tab_active
                                    } else if hover_fade > 0.0 {
                                        palette().bg_tab_inactive.lerp_to_gamma(palette().bg_tab_hover, hover_fade)
                                    } else {
                                        palette().bg_tab_inactive
                                    };
                                    ui.painter().rect_filled(rect, 0.0, bg);

                                    let icon_rect = Rect::from_center_size(
                                        Pos2::new(
                                            rect.left() + SPACING_MD + ICON_SIZE_FILE * 0.5,
                                            rect.center().y,
                                        ),
                                        Vec2::splat(ICON_SIZE_FILE),
                                    );
                                    file_icon_image(tab.icon_kind, ICON_SIZE_FILE)
                                        .paint_at(ui, icon_rect);

                                    let text_left = icon_rect.right() + SPACING_SM;
                                    let max_text_w =
                                        (close_hit_rect.left() - SPACING_SM - text_left).max(0.0);
                                    if max_text_w > SPACING_XS {
                                        let text_color = if is_active {
                                            palette().text_bright
                                        } else if tab_hovered {
                                            palette().text_primary
                                        } else {
                                            palette().text_secondary
                                        };
                                        let mut job = egui::text::LayoutJob::single_section(
                                            tab.name.clone(),
                                            egui::TextFormat {
                                                font_id: font.clone(),
                                                color: text_color,
                                                italics: false,
                                                ..Default::default()
                                            },
                                        );
                                        job.wrap.max_width = max_text_w;
                                        job.wrap.max_rows = 1;
                                        job.wrap.break_anywhere = true;
                                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                                        let text_pos = Pos2::new(
                                            text_left,
                                            rect.center().y - galley.size().y * 0.5,
                                        );
                                        ui.painter().galley(text_pos, galley, text_color);
                                    }

                                    let close_hover_fade = animate_hover_fade(
                                        ui.ctx(),
                                        ui.make_persistent_id(("tab_close_bg_fade", &tab.id)),
                                        close_resp.hovered(),
                                    );
                                    if close_hover_fade > 0.0 {
                                        ui.painter().rect_filled(
                                            close_hit_rect,
                                            CornerRadius::same(CORNER_RADIUS_SM),
                                            bg.lerp_to_gamma(
                                                palette().bg_button_secondary_hover,
                                                close_hover_fade,
                                            ),
                                        );
                                    }

                                    let close_icon_fade = animate_hover_fade(
                                        ui.ctx(),
                                        ui.make_persistent_id(("tab_close_icon_fade", &tab.id)),
                                        is_active || tab_hovered,
                                    );

                                    if is_dirty && !close_resp.hovered() {
                                        let dot_rect = Rect::from_center_size(
                                            close_center,
                                            Vec2::splat(ICON_SIZE_DOT),
                                        );
                                        ui_icon_image(
                                            UiIcon::DirtyDot,
                                            ICON_SIZE_DOT,
                                            palette().dirty_indicator,
                                        )
                                        .paint_at(ui, dot_rect);
                                    } else if is_dirty || close_icon_fade > 0.0 {
                                        let opacity = if is_dirty { 1.0 } else { close_icon_fade };
                                        let x_rect = Rect::from_center_size(
                                            close_center,
                                            Vec2::splat(ICON_SIZE_UI),
                                        );
                                        let x_tint = if is_active || close_resp.hovered() {
                                            palette().text_primary
                                        } else {
                                            palette().text_secondary
                                        }
                                        .gamma_multiply(opacity);
                                        ui_icon_image(UiIcon::Close, ICON_SIZE_UI, x_tint)
                                            .paint_at(ui, x_rect);
                                    }

                                    if !overlay_blocked {
                                        if close_resp.clicked()
                                            || resp.clicked_by(PointerButton::Middle)
                                        {
                                            close_idx = Some(idx);
                                        } else if resp.double_clicked() {
                                            pin_idx = Some(idx);
                                            activate_idx = Some(idx);
                                        } else if resp.secondary_clicked()
                                            && let Some(pos) = resp.interact_pointer_pos()
                                        {
                                            state.menus.open_tab_context_menu(idx, pos);
                                        } else if resp.clicked() {
                                            activate_idx = Some(idx);
                                        }

                                        if resp.drag_started()
                                            && !close_resp.hovered()
                                            && let Some(pos) = resp.interact_pointer_pos()
                                            && !close_hit_rect.contains(pos)
                                        {
                                            drag_started_idx = Some((idx, pos.x));
                                        }
                                    }
                }
            });
        },
    );

    if show_md_toggle && let Some(active_idx) = state.tabs.active_index {
        let right_slot_rect = Rect::from_min_max(
            Pos2::new(strip_rect.right(), full_rect.top()),
            full_rect.max,
        );
        let slot_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(right_slot_rect)
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        let preview_rect = Rect::from_center_size(
            right_slot_rect.center(),
            Vec2::splat(TABBAR_HEIGHT),
        );
        let is_preview = state.tabs.tabs[active_idx].is_markdown_preview;
        let resp = slot_ui
            .interact(
                preview_rect,
                slot_ui.scope_id().with("tabbar_md_preview_toggle"),
                Sense::click(),
            )
            .on_hover_text(TOOLTIP_TOGGLE_MARKDOWN_PREVIEW);
        let bg_fade = animate_hover_fade(
            slot_ui.ctx(),
            slot_ui.make_persistent_id("tabbar_md_preview_bg_fade"),
            is_preview || resp.hovered(),
        );
        if bg_fade > 0.0 {
            let bg_color = if is_preview { palette().bg_active_row } else { palette().bg_hover };
            slot_ui.painter().rect_filled(
                preview_rect,
                CornerRadius::same(CORNER_RADIUS_SM),
                bg_color.gamma_multiply(bg_fade),
            );
        }
        let icon_rect =
            Rect::from_center_size(preview_rect.center(), Vec2::splat(ICON_SIZE_UI));
        let tint = if is_preview || resp.hovered() {
            palette().text_bright
        } else {
            palette().text_secondary
        };
        ui_icon_image(UiIcon::Preview, ICON_SIZE_UI, tint).paint_at(&slot_ui, icon_rect);
        if !overlay_blocked && resp.clicked() {
            actions.push(UiAction::ToggleMarkdownPreview(active_idx));
        }
    }

    if overlay_blocked {
        state.tabs.end_drag();
    } else if let Some((idx, origin_x)) = drag_started_idx {
        state.tabs.drag.dragging_index = Some(idx);
        state.tabs.drag.drag_origin_x = origin_x;
        state.tabs.drag.is_active = false;
    }

    if !overlay_blocked && state.tabs.drag.dragging_index.is_some() {
        if ui.input(|input| input.pointer.primary_down()) {
            if let Some(pos) = ui.input(|input| input.pointer.latest_pos()) {
                state.tabs.update_drag_swap(pos.x, &tab_centers);
            }
        } else {
            state.tabs.end_drag();
        }
    }

    if let Some(idx) = pin_idx {
        state.tabs.pin_tab(idx);
    }
    if let Some(idx) = activate_idx {
        state.tabs.active_index = Some(idx);
        state.recompute_find_for_active();
        state.mark_session_dirty();
    }
    if let Some(idx) = close_idx {
        actions.push(UiAction::CloseEditorTab(idx));
    }
}
