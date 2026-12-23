use crate::constants::editor::{FONT_SIZE_H2, FONT_SIZE_SMALL, FONT_SIZE_UI};
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_SM, SPACING_LG, SPACING_MD, SPACING_SM, SPACING_XS,
};
use crate::editor::markdown::{MarkdownPreviewEngine, WelcomeAction, drain_opened_links};
use crate::i18n::en::{
    WELCOME_RECENT_EMPTY, WELCOME_RECENT_HEADING, WELCOME_SHOW_ON_STARTUP,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::scroll::read_mouse_wheel_delta;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{show_editor_scroll_area, window_corner_radius};
use crate::utils::fade::animate_hover_fade;
use crate::utils::path::get_base_name;
use egui::{
    CornerRadius, CursorIcon, FontId, Frame, Id, Label, Margin, Rect, RichText, ScrollArea, Sense,
    Vec2,
};

pub fn show_markdown_view(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    tab_index: usize,
    md_engine: &mut MarkdownPreviewEngine,
    actions: &mut Vec<UiAction>,
) {
    let overlay_blocked = state.modal.is_open() || state.menus.is_any_open();

    let WorkspaceState {
        tabs,
        recent_folders,
        show_welcome_on_startup,
        ..
    } = state;
    let show_welcome_on_startup = *show_welcome_on_startup;
    let Some(tab) = tabs.tabs.get_mut(tab_index) else {
        return;
    };
    let is_welcome = tab.is_welcome();
    let current_scroll_y = tab.scroll.current_y;
    let scroll_salt_id = Id::unique("markdown_preview_scroll").with(&tab.id);
    let viewer_id = Id::unique("md_viewer").with(&tab.id);
    let base_file_path = tab.file_path().map(ToOwned::to_owned);
    let markdown_text = tab.cached_text_str();

    let mut content_height = 0.0_f32;
    let mut viewport_height = 0.0_f32;
    let mut scroll_rect = Rect::NOTHING;
    let mut new_scroll_y = current_scroll_y;

    Frame::new()
        .fill(palette().bg_editor)
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: 0,
            se: window_corner_radius(state.is_maximized),
        })
        .inner_margin(Margin::symmetric(SPACING_LG as i8, SPACING_MD as i8))
        .show(ui, |ui| {
            let output = show_editor_scroll_area(
                ui,
                ScrollArea::vertical()
                    .id_salt(scroll_salt_id)
                    .scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR)
                    .auto_shrink([false, false])
                    .scroll_offset(Vec2::new(0.0, current_scroll_y)),
                |ui| {
                    ui.set_max_width(ui.available_width());
                    md_engine.show(viewer_id, ui, markdown_text, base_file_path.as_deref());

                    if is_welcome {
                        ui.add_space(SPACING_MD);
                        ui.add(
                            Label::new(
                                RichText::new(WELCOME_RECENT_HEADING)
                                    .font(FontId::proportional(FONT_SIZE_H2))
                                    .color(palette().text_bright),
                            )
                            .selectable(false),
                        );
                        ui.add_space(SPACING_SM);

                        if recent_folders.is_empty() {
                            ui.add(
                                Label::new(
                                    RichText::new(WELCOME_RECENT_EMPTY)
                                        .font(FontId::proportional(FONT_SIZE_UI))
                                        .color(palette().text_muted),
                                )
                                .selectable(false),
                            );
                        } else {
                            for folder in recent_folders.iter() {
                                let name = get_base_name(folder);
                                let row_id = ui.scope_id().with("welcome_recent").with(folder);
                                let desired = Vec2::new(
                                    ui.available_width(),
                                    SPACING_LG,
                                );
                                let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
                                let hover_fade = animate_hover_fade(
                                    ui.ctx(),
                                    row_id,
                                    !overlay_blocked && resp.hovered(),
                                );
                                if hover_fade > 0.0 {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(CORNER_RADIUS_SM),
                                        palette().bg_hover.gamma_multiply(hover_fade),
                                    );
                                }
                                if !overlay_blocked && resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                let text_y = rect.center().y;
                                let name_galley = ui.painter().layout_no_wrap(
                                    name,
                                    FontId::proportional(FONT_SIZE_UI),
                                    palette().text_accent,
                                );
                                let name_pos = egui::Pos2::new(
                                    rect.left() + SPACING_XS,
                                    text_y - name_galley.size().y * 0.5,
                                );
                                let path_x = name_pos.x + name_galley.size().x + SPACING_SM;
                                ui.painter().galley(name_pos, name_galley, palette().text_accent);

                                let path_galley = ui.painter().layout_no_wrap(
                                    folder.clone(),
                                    FontId::proportional(FONT_SIZE_SMALL),
                                    palette().text_secondary,
                                );
                                let path_pos = egui::Pos2::new(
                                    path_x,
                                    text_y - path_galley.size().y * 0.5,
                                );
                                ui.painter().galley(path_pos, path_galley, palette().text_secondary);

                                if !overlay_blocked && resp.clicked() {
                                    actions.push(UiAction::OpenFolder(folder.clone()));
                                }
                            }
                        }

                        ui.add_space(SPACING_LG);
                        let check_desired = Vec2::new(
                            ui.available_width(),
                            SPACING_LG,
                        );
                        let (check_row, check_resp) =
                            ui.allocate_exact_size(check_desired, Sense::click());
                        if !overlay_blocked && check_resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        let box_rect = Rect::from_min_size(
                            egui::Pos2::new(
                                check_row.left(),
                                check_row.center().y - ICON_SIZE_UI * 0.5,
                            ),
                            Vec2::splat(ICON_SIZE_UI),
                        );
                        ui.painter().rect_filled(
                            box_rect,
                            CornerRadius::same(CORNER_RADIUS_SM),
                            if show_welcome_on_startup {
                                palette().bg_button_secondary
                            } else {
                                palette().bg_input
                            },
                        );
                        if show_welcome_on_startup {
                            ui_icon_image(UiIcon::Check, ICON_SIZE_UI, palette().text_primary)
                                .paint_at(ui, box_rect);
                        }
                        let label_galley = ui.painter().layout_no_wrap(
                            WELCOME_SHOW_ON_STARTUP.to_owned(),
                            FontId::proportional(FONT_SIZE_UI),
                            palette().text_secondary,
                        );
                        ui.painter().galley(
                            egui::Pos2::new(
                                box_rect.right() + SPACING_SM,
                                check_row.center().y - label_galley.size().y * 0.5,
                            ),
                            label_galley,
                            palette().text_secondary,
                        );
                        if !overlay_blocked && check_resp.clicked() {
                            actions.push(UiAction::ToggleShowWelcomeOnStartup);
                        }
                    }
                },
            );

            content_height = output.content_size.y;
            viewport_height = output.inner_rect.height();
            scroll_rect = output.inner_rect;
            new_scroll_y = output.state.clamped_offset().y;
        });

    let links = drain_opened_links(ui.ctx(), base_file_path.as_deref());
    if !overlay_blocked {
        for action in links.welcome_actions {
            match action {
                WelcomeAction::NewFile => actions.push(UiAction::RequestCreateNewFile),
                WelcomeAction::OpenFile => actions.push(UiAction::RequestOpenFile),
                WelcomeAction::OpenFolder => actions.push(UiAction::RequestOpenFolder),
            }
        }
        for url in links.external_urls {
            actions.push(UiAction::OpenExternalUrl(url));
        }
        for path in links.local_paths {
            actions.push(UiAction::OpenLocalFileLink(path));
        }
    }

    let max_y = (content_height - viewport_height).max(0.0);
    let wheel_delta = if !overlay_blocked && ui.rect_contains_pointer(scroll_rect) {
        read_mouse_wheel_delta(ui)
    } else {
        Vec2::ZERO
    };
    let dt = ui.input(|i| i.stable_dt);

    if let Some(tab) = state.tabs.tabs.get_mut(tab_index) {
        tab.scroll.clamp_targets(0.0, max_y);
        if (new_scroll_y - tab.scroll.current_y).abs() > 1.0 && wheel_delta == Vec2::ZERO {
            tab.scroll.set_immediate(0.0, new_scroll_y, 0.0, max_y);
        }
        if wheel_delta.y.abs() > 0.0 {
            tab.scroll.add_wheel_delta(0.0, wheel_delta.y, 0.0, max_y);
        }
        if tab.scroll.step(dt) {
            ui.ctx().request_repaint();
        }
    }
}
