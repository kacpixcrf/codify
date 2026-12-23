use crate::constants::editor::{FONT_SIZE_H2, FONT_SIZE_UI};
use crate::constants::layout::{SPACING_SM, STATUS_BAR_HEIGHT};
use crate::editor::highlighter::SyntaxHighlighter;
use crate::editor::markdown::MarkdownPreviewEngine;
use crate::i18n::en::{BINARY_FILE_NOTICE, EMPTY_EDITOR_SUBTITLE, EMPTY_EDITOR_TITLE};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::editor::code_view::show_code_view;
use crate::ui::editor::find_replace::show_find_replace_overlay;
use crate::ui::editor::markdown_view::show_markdown_view;
use crate::ui::editor::tab_bar::show_tab_bar;
use crate::ui::layout::status_bar::show_status_bar;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::window_corner_radius;
use egui::{CornerRadius, FontId, Frame, Layout, Pos2, Rect, Stroke, UiBuilder};

pub fn show_editor_workspace(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    highlighter: &SyntaxHighlighter,
    md_engine: &mut MarkdownPreviewEngine,
    actions: &mut Vec<UiAction>,
) {
    let ctx = ui.ctx().clone();
    let bottom_right_radius = window_corner_radius(state.is_maximized);
    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(palette().bg_editor)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 0,
                    se: bottom_right_radius,
                }),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            if !state.tabs.tabs.is_empty() {
                show_tab_bar(ui, state, actions);
            }

            let active_idx = state.tabs.active_index;
            let show_status = active_idx
                .and_then(|idx| state.tabs.tabs.get(idx))
                .is_some_and(|tab| !tab.is_welcome() && !tab.is_binary);
            let available = ui.available_rect_before_wrap();
            let body_height = if show_status {
                (available.height() - STATUS_BAR_HEIGHT).max(0.0)
            } else {
                available.height()
            };
            let body_rect = Rect::from_min_max(
                available.min,
                Pos2::new(available.right(), available.top() + body_height),
            );
            let mut body_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(Layout::top_down(egui::Align::Min)),
            );
            body_ui.spacing_mut().item_spacing.y = 0.0;

            match active_idx.and_then(|idx| state.tabs.tabs.get(idx).map(|t| (idx, t))) {
                Some((_idx, tab)) if tab.is_binary => {
                    show_centered_message(&mut body_ui, EMPTY_EDITOR_TITLE, BINARY_FILE_NOTICE);
                }
                Some((idx, tab)) if tab.is_markdown_preview => {
                    show_markdown_view(&mut body_ui, state, idx, md_engine, actions);
                }
                Some((idx, _)) => {
                    show_code_view(&mut body_ui, state, idx, highlighter, actions);
                }
                None => {
                    show_centered_message(&mut body_ui, EMPTY_EDITOR_TITLE, EMPTY_EDITOR_SUBTITLE);
                }
            }

            if show_status {
                let status_rect = Rect::from_min_max(
                    Pos2::new(available.left(), body_rect.bottom()),
                    available.max,
                );
                let mut status_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(status_rect)
                        .layout(Layout::top_down(egui::Align::Min)),
                );
                status_ui.spacing_mut().item_spacing.y = 0.0;
                show_status_bar(&mut status_ui, state, actions);
            }

            let show_find = active_idx
                .and_then(|idx| state.tabs.tabs.get(idx))
                .is_some_and(|tab| !tab.is_binary && !tab.is_welcome());
            if show_find {
                show_find_replace_overlay(&ctx, body_rect, state);
            }
        });
}

fn show_centered_message(ui: &mut egui::Ui, heading: &str, subtitle: &str) {
    let available = ui.available_rect_before_wrap();
    let heading_galley = ui.painter().layout_no_wrap(
        heading.to_owned(),
        FontId::proportional(FONT_SIZE_H2),
        palette().text_secondary,
    );
    let subtitle_galley = ui.painter().layout(
        subtitle.to_owned(),
        FontId::proportional(FONT_SIZE_UI),
        palette().text_muted,
        available.width(),
    );
    let total_height = heading_galley.size().y + SPACING_SM + subtitle_galley.size().y;
    let top_y = (available.center().y - total_height * 0.5).max(available.top());

    let heading_pos = egui::Pos2::new(
        available.center().x - heading_galley.size().x * 0.5,
        top_y,
    );
    let subtitle_pos = egui::Pos2::new(
        available.center().x - subtitle_galley.size().x * 0.5,
        top_y + heading_galley.size().y + SPACING_SM,
    );
    ui.painter()
        .galley(heading_pos, heading_galley, palette().text_secondary);
    ui.painter()
        .galley(subtitle_pos, subtitle_galley, palette().text_muted);
    ui.allocate_rect(available, egui::Sense::hover());
}
