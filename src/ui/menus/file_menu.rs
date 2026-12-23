use crate::constants::layout::{
    MENU_MIN_WIDTH, MENU_POPUP_HEIGHT, MENU_VIEWPORT_MARGIN, TITLEBAR_HEIGHT,
};
use crate::i18n::en::{
    FILE_AUTO_SAVE, FILE_CLEAR_RECENT, FILE_CLOSE_EDITOR, FILE_CLOSE_FOLDER, FILE_CLOSE_WINDOW,
    FILE_EXIT, FILE_NEW_FILE, FILE_NEW_TEXT_FILE, FILE_NEW_WINDOW, FILE_OPEN_FILE,
    FILE_OPEN_FOLDER, FILE_OPEN_RECENT, FILE_RECENT_EMPTY, FILE_SAVE, FILE_SAVE_ALL, FILE_SAVE_AS,
    SHORTCUT_CLOSE_EDITOR, SHORTCUT_CLOSE_FOLDER, SHORTCUT_CLOSE_WINDOW, SHORTCUT_EXIT,
    SHORTCUT_NEW_TEXT_FILE, SHORTCUT_NEW_WINDOW, SHORTCUT_OPEN_FILE, SHORTCUT_OPEN_FOLDER,
    SHORTCUT_SAVE, SHORTCUT_SAVE_AS,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::menus::popup_menu::{
    MenuItemSpec, clamp_popup_pos, configure_menu_scroll, draw_menu_item, draw_menu_separator,
    dropdown_bounds_below, menu_frame, popup_max_content_height,
};
use crate::ui::theme::style::show_editor_scroll_area;
use crate::utils::fade::{animate_overlay_fade, resolve_overlay_snapshot};
use egui::{Id, Order, Pos2, Rect, ScrollArea, Vec2};

#[derive(Clone)]
struct FileMenuSnapshot {
    anchor: Pos2,
    has_saveable_active: bool,
    has_dirty_file: bool,
    has_active_tab: bool,
    has_root: bool,
    recent_folders: Vec<String>,
}

pub fn show_file_menu(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let menu_fade_id = Id::unique("codify_file_menu_fade");
    let sub_fade_id = Id::unique("codify_file_recent_fade");
    let menu_snap_id = Id::unique("codify_file_menu_snap");
    let sub_snap_id = Id::unique("codify_file_recent_snap");
    let main_size_id = Id::unique("codify_file_menu_size");
    let sub_size_id = Id::unique("codify_file_recent_size");
    if state.modal.is_open() {
        animate_overlay_fade(ctx, menu_fade_id, false);
        animate_overlay_fade(ctx, sub_fade_id, false);
        resolve_overlay_snapshot::<FileMenuSnapshot>(ctx, menu_snap_id, None, 0.0);
        resolve_overlay_snapshot::<Pos2>(ctx, sub_snap_id, None, 0.0);
        return;
    }
    let is_open = state.menus.file_menu_open;
    let fade = animate_overlay_fade(ctx, menu_fade_id, is_open);

    let last_main_size = ctx
        .data(|d| d.get_temp::<Vec2>(main_size_id))
        .unwrap_or_else(|| Vec2::new(MENU_MIN_WIDTH, MENU_POPUP_HEIGHT));
    let last_sub_size = ctx
        .data(|d| d.get_temp::<Vec2>(sub_size_id))
        .unwrap_or_else(|| Vec2::new(MENU_MIN_WIDTH, MENU_POPUP_HEIGHT));

    let active_snap = is_open.then(|| {
        let anchor = state
            .menus
            .file_menu_anchor
            .unwrap_or_else(|| Pos2::new(MENU_VIEWPORT_MARGIN, TITLEBAR_HEIGHT));
        FileMenuSnapshot {
            anchor,
            has_saveable_active: state
                .tabs
                .active_tab()
                .is_some_and(|tab| !tab.is_welcome() && !tab.is_binary),
            has_dirty_file: state
                .tabs
                .tabs
                .iter()
                .any(|tab| tab.file_path().is_some() && tab.is_dirty()),
            has_active_tab: state.tabs.active_tab().is_some(),
            has_root: state.root.is_some(),
            recent_folders: state.recent_folders.clone(),
        }
    });

    let Some(snap) = resolve_overlay_snapshot(ctx, menu_snap_id, active_snap.as_ref(), fade) else {
        animate_overlay_fade(ctx, sub_fade_id, false);
        resolve_overlay_snapshot::<Pos2>(ctx, sub_snap_id, None, 0.0);
        return;
    };

    let (clamped_anchor, main_constrain, main_max_height) =
        dropdown_bounds_below(ctx, snap.anchor, last_main_size.x);
    let has_saveable_active = snap.has_saveable_active;
    let has_dirty_file = snap.has_dirty_file;
    let has_active_tab = snap.has_active_tab;
    let has_root = snap.has_root;
    let recent_folders = snap.recent_folders;

    let mut recent_anchor: Option<Pos2> = None;
    let mut recent_trigger_rect = Rect::NOTHING;
    let mut close_menu = false;

    let area_resp = egui::Area::new(Id::unique("codify_file_menu"))
        .order(Order::Foreground)
        .interactable(is_open)
        .fade_in(false)
        .fixed_pos(clamped_anchor)
        .constrain_to(main_constrain)
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            menu_frame().show(ui, |ui| {
                configure_menu_scroll(ui);
                ui.spacing_mut().item_spacing.y = 0.0;
                show_editor_scroll_area(
                    ui,
                    ScrollArea::vertical()
                        .id_salt("codify_file_menu_scroll")
                        .max_height(main_max_height)
                        .auto_shrink([true, true]),
                    |ui| {
                        ui.set_width(MENU_MIN_WIDTH);
                        ui.spacing_mut().item_spacing.y = 0.0;

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_NEW_TEXT_FILE).shortcut(SHORTCUT_NEW_TEXT_FILE),
                            "new_text_file",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::NewTextFile);
                            close_menu = true;
                        }
                        if draw_menu_item(ui, MenuItemSpec::item(FILE_NEW_FILE), "new_file")
                            .clicked()
                        {
                            actions.push(UiAction::RequestCreateNewFile);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_NEW_WINDOW).shortcut(SHORTCUT_NEW_WINDOW),
                            "new_window",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::NewWindow);
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_OPEN_FILE).shortcut(SHORTCUT_OPEN_FILE),
                            "open_file",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::RequestOpenFile);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_OPEN_FOLDER).shortcut(SHORTCUT_OPEN_FOLDER),
                            "open_folder",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::RequestOpenFolder);
                            close_menu = true;
                        }

                        let recent_resp = draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_OPEN_RECENT).submenu(),
                            "open_recent",
                        );
                        recent_trigger_rect = recent_resp.rect;
                        if is_open && (recent_resp.hovered() || recent_resp.clicked()) {
                            state.menus.file_recent_submenu_open = true;
                        }
                        if is_open && state.menus.file_recent_submenu_open {
                            let screen = ctx.content_rect();
                            let fits_right = recent_resp.rect.right()
                                + last_sub_size.x
                                + MENU_VIEWPORT_MARGIN
                                <= screen.right();
                            let sub_x = if fits_right {
                                recent_resp.rect.right()
                            } else {
                                recent_resp.rect.left() - last_sub_size.x
                            };
                            recent_anchor = Some(Pos2::new(sub_x, recent_resp.rect.top()));
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_SAVE)
                                .shortcut(SHORTCUT_SAVE)
                                .enabled(has_saveable_active),
                            "save",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::SaveActive);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_SAVE_AS)
                                .shortcut(SHORTCUT_SAVE_AS)
                                .enabled(has_saveable_active),
                            "save_as",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::SaveAsActive);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_SAVE_ALL).enabled(has_dirty_file),
                            "save_all",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::SaveAll);
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_AUTO_SAVE).checked(state.auto_save),
                            "auto_save",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::ToggleAutoSave);
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_CLOSE_EDITOR)
                                .shortcut(SHORTCUT_CLOSE_EDITOR)
                                .enabled(has_active_tab),
                            "close_editor",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::CloseActiveEditor);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_CLOSE_FOLDER)
                                .shortcut(SHORTCUT_CLOSE_FOLDER)
                                .enabled(has_root),
                            "close_folder",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::CloseFolder);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_CLOSE_WINDOW).shortcut(SHORTCUT_CLOSE_WINDOW),
                            "close_window",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::CloseWindow);
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(FILE_EXIT).shortcut(SHORTCUT_EXIT),
                            "exit",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::ExitApp);
                            close_menu = true;
                        }
                    },
                );
            });
        });
    let main_rect = area_resp.response.rect;
    ctx.data_mut(|d| d.insert_temp(main_size_id, main_rect.size()));

    let sub_open = is_open && recent_anchor.is_some();
    let sub_fade = animate_overlay_fade(ctx, sub_fade_id, sub_open);
    let active_sub_pos = if sub_open {
        recent_anchor.as_ref()
    } else {
        None
    };
    let submenu_rect =
        if let Some(sub_pos) = resolve_overlay_snapshot(ctx, sub_snap_id, active_sub_pos, sub_fade)
        {
            let clamped_sub = clamp_popup_pos(ctx, sub_pos, last_sub_size);
            let sub_max_height = popup_max_content_height(ctx, clamped_sub.y);
            let sub_resp = egui::Area::new(Id::unique("codify_file_recent_submenu"))
                .order(Order::Tooltip)
                .interactable(sub_open)
                .fade_in(false)
                .fixed_pos(clamped_sub)
                .constrain_to(ctx.content_rect().shrink(MENU_VIEWPORT_MARGIN))
                .show(ctx, |ui| {
                    ui.set_opacity(sub_fade);
                    menu_frame().show(ui, |ui| {
                        configure_menu_scroll(ui);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        show_editor_scroll_area(
                            ui,
                            ScrollArea::vertical()
                                .id_salt("codify_file_recent_scroll")
                                .max_height(sub_max_height)
                                .auto_shrink([true, true]),
                            |ui| {
                                ui.set_width(MENU_MIN_WIDTH);
                                ui.spacing_mut().item_spacing.y = 0.0;
                                if recent_folders.is_empty() {
                                    draw_menu_item(
                                        ui,
                                        MenuItemSpec::item(FILE_RECENT_EMPTY).enabled(false),
                                        "recent_empty",
                                    );
                                } else {
                                    for (idx, folder) in recent_folders.iter().enumerate() {
                                        if draw_menu_item(
                                            ui,
                                            MenuItemSpec::item(folder),
                                            &format!("recent_{idx}"),
                                        )
                                        .clicked()
                                        {
                                            actions.push(UiAction::OpenFolder(folder.clone()));
                                            close_menu = true;
                                        }
                                    }
                                    draw_menu_separator(ui);
                                    if draw_menu_item(
                                        ui,
                                        MenuItemSpec::item(FILE_CLEAR_RECENT),
                                        "clear_recent",
                                    )
                                    .clicked()
                                    {
                                        actions.push(UiAction::ClearRecentFolders);
                                        close_menu = true;
                                    }
                                }
                            },
                        );
                    });
                });
            ctx.data_mut(|d| d.insert_temp(sub_size_id, sub_resp.response.rect.size()));
            sub_resp.response.rect
        } else {
            Rect::NOTHING
        };

    if is_open {
        if let Some(pos) = ctx.input(|input| input.pointer.latest_pos())
            && main_rect.contains(pos)
            && !recent_trigger_rect.contains(pos)
            && !submenu_rect.contains(pos)
        {
            state.menus.file_recent_submenu_open = false;
        }
        let esc_pressed = ctx.input(|input| input.key_pressed(egui::Key::Escape));
        let toggle_button_rect = state.menus.file_menu_button_rect;
        let clicked_outside = ctx.input(|input| {
            if !input.pointer.any_pressed() {
                return false;
            }
            let Some(pos) = input.pointer.interact_pos() else {
                return true;
            };
            let on_toggle_button = toggle_button_rect.is_some_and(|rect| rect.contains(pos));
            !main_rect.contains(pos) && !submenu_rect.contains(pos) && !on_toggle_button
        });

        if close_menu || esc_pressed || clicked_outside {
            state.menus.close_menus();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::layout::{WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT};
    use crate::ui::icons::register_image_loaders;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::{RawInput, Shape};

    #[test]
    fn scrolling_file_menu_keeps_scrollbar_clear_of_shortcuts() {
        let ctx = egui::Context::default();
        register_image_loaders(&ctx);
        configure_fonts(&ctx);
        let mut state = WorkspaceState::default();
        apply_theme(
            &ctx,
            state.settings.theme,
            state.settings.ui_font_size,
            state.settings.editor_font_size,
        );
        state.menus.file_menu_open = true;
        state.menus.file_menu_anchor = Some(Pos2::new(MENU_VIEWPORT_MARGIN, TITLEBAR_HEIGHT));

        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT);
        let mut time = 0.0;
        let mut last_shapes = Vec::new();

        for _ in 0..16 {
            time += 1.0 / 64.0;
            let mut actions = Vec::new();
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(time),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let c = ui.ctx().clone();
                show_file_menu(&c, &mut state, &mut actions);
            });
            last_shapes = out.shapes;
            out.textures_delta.clear();
        }

        let mut max_shortcut_right = 0.0_f32;
        let mut scrollbar_left: Option<f32> = None;

        for clipped in &last_shapes {
            match &clipped.shape {
                Shape::Text(text_shape)
                    if text_shape.galley.text().starts_with("Ctrl+") =>
                {
                    let right = text_shape.pos.x + text_shape.galley.rect.width();
                    max_shortcut_right = max_shortcut_right.max(right);
                }
                Shape::Rect(rect_shape)
                    if rect_shape.rect.width() <= 10.0
                        && rect_shape.rect.height() >= 32.0
                        && rect_shape.rect.left() > MENU_MIN_WIDTH * 0.5 =>
                {
                    scrollbar_left = Some(
                        scrollbar_left
                            .map_or(rect_shape.rect.left(), |prev| prev.min(rect_shape.rect.left())),
                    );
                }
                _ => {}
            }
        }

        assert!(max_shortcut_right > 0.0);
        let Some(bar_left) = scrollbar_left else {
            panic!("expected scrollbar thumb when file menu overflows vertically");
        };
        assert!(bar_left > max_shortcut_right);
    }
}
