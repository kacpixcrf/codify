use crate::constants::layout::{MENU_MIN_WIDTH, MENU_VIEWPORT_MARGIN};
use crate::i18n::en::{
    CONTEXT_COLLAPSE_FOLDERS, CONTEXT_COPY, CONTEXT_COPY_PATH, CONTEXT_COPY_RELATIVE_PATH,
    CONTEXT_CUT, CONTEXT_DELETE, CONTEXT_NEW_FILE, CONTEXT_NEW_FOLDER,
    CONTEXT_OPEN_CONTAINING_FOLDER, CONTEXT_PASTE, CONTEXT_REFRESH, CONTEXT_RENAME,
    MODAL_DELETE_ITEMS_SUFFIX, SHORTCUT_COPY, SHORTCUT_COPY_PATH, SHORTCUT_COPY_RELATIVE_PATH,
    SHORTCUT_CUT, SHORTCUT_DELETE, SHORTCUT_OPEN_CONTAINING_FOLDER, SHORTCUT_PASTE,
    SHORTCUT_RENAME,
};
use crate::models::explorer::ContextTargetKind;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::menus::popup_menu::{
    MenuItemSpec, clamped_popup_pos_with_memory, draw_menu_item, draw_menu_separator, menu_frame,
    should_dismiss_popup,
};
use crate::utils::fade::{animate_overlay_fade, resolve_overlay_snapshot};
use crate::utils::path::get_parent_dir;
use egui::{Id, Order};

pub fn show_explorer_context_menu(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let fade_id = Id::unique("codify_context_menu_fade");
    let snap_id = Id::unique("codify_context_menu_snap");
    let size_id = Id::unique("codify_context_menu_size");
    if state.modal.is_open() {
        animate_overlay_fade(ctx, fade_id, false);
        resolve_overlay_snapshot::<crate::state::menus::ContextMenuState>(ctx, snap_id, None, 0.0);
        return;
    }
    let is_open = state.menus.context_menu.is_some();
    let fade = animate_overlay_fade(ctx, fade_id, is_open);
    let Some(menu) =
        resolve_overlay_snapshot(ctx, snap_id, state.menus.context_menu.as_ref(), fade)
    else {
        return;
    };
    let clamped_pos = clamped_popup_pos_with_memory(ctx, size_id, menu.position);
    let can_paste = state.explorer.clipboard.is_some();
    let mut close_menu = false;

    let area_resp = egui::Area::new(Id::unique("codify_explorer_context_menu"))
        .order(Order::Foreground)
        .interactable(is_open)
        .fade_in(false)
        .fixed_pos(clamped_pos)
        .constrain_to(ctx.content_rect().shrink(MENU_VIEWPORT_MARGIN))
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            menu_frame().show(ui, |ui| {
                ui.set_width(MENU_MIN_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                match menu.target_kind {
                    ContextTargetKind::File | ContextTargetKind::Folder => {
                        let target_path = menu.target_path.clone().unwrap_or_default();
                        let target_name = menu.target_name.clone().unwrap_or_default();
                        let is_dir = menu.target_kind == ContextTargetKind::Folder;

                        if is_dir {
                            if draw_menu_item(ui, MenuItemSpec::item(CONTEXT_NEW_FILE), "ctx_nf")
                                .clicked()
                            {
                                let _ = state.explorer.expand_path(&target_path);
                                state.explorer.begin_inline_new_file(target_path.clone());
                                close_menu = true;
                            }
                            if draw_menu_item(ui, MenuItemSpec::item(CONTEXT_NEW_FOLDER), "ctx_nd")
                                .clicked()
                            {
                                let _ = state.explorer.expand_path(&target_path);
                                state.explorer.begin_inline_new_folder(target_path.clone());
                                close_menu = true;
                            }
                            draw_menu_separator(ui);
                        }

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_OPEN_CONTAINING_FOLDER)
                                .shortcut(SHORTCUT_OPEN_CONTAINING_FOLDER),
                            "ctx_reveal",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::RevealInFileManager(target_path.clone()));
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_CUT).shortcut(SHORTCUT_CUT),
                            "ctx_cut",
                        )
                        .clicked()
                        {
                            let targets = state.explorer.selection_for_action(&target_path);
                            state.cut_paths_to_explorer_clipboard(targets);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_COPY).shortcut(SHORTCUT_COPY),
                            "ctx_copy",
                        )
                        .clicked()
                        {
                            let targets = state.explorer.selection_for_action(&target_path);
                            state.copy_paths_to_explorer_clipboard(targets);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_PASTE)
                                .shortcut(SHORTCUT_PASTE)
                                .enabled(can_paste),
                            "ctx_paste",
                        )
                        .clicked()
                        {
                            let paste_dir = if is_dir {
                                target_path.clone()
                            } else {
                                get_parent_dir(&target_path)
                            };
                            if !paste_dir.is_empty() {
                                state.paste_into_directory(&paste_dir);
                            }
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_COPY_PATH).shortcut(SHORTCUT_COPY_PATH),
                            "ctx_copy_path",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::CopyPathToClipboard(target_path.clone()));
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_COPY_RELATIVE_PATH)
                                .shortcut(SHORTCUT_COPY_RELATIVE_PATH),
                            "ctx_copy_rel",
                        )
                        .clicked()
                        {
                            actions.push(UiAction::CopyRelativePathToClipboard(
                                target_path.clone(),
                            ));
                            close_menu = true;
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_RENAME).shortcut(SHORTCUT_RENAME),
                            "ctx_rename",
                        )
                        .clicked()
                        {
                            let parent = get_parent_dir(&target_path);
                            state.explorer.begin_inline_rename(
                                parent,
                                target_path.clone(),
                                target_name.clone(),
                                is_dir,
                            );
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_DELETE).shortcut(SHORTCUT_DELETE),
                            "ctx_delete",
                        )
                        .clicked()
                        {
                            let shift_down = ctx.input(|input| input.modifiers.shift);
                            let targets = state.explorer.selection_for_action(&target_path);
                            let label = if targets.len() == 1 {
                                target_name
                            } else {
                                format!("{} {MODAL_DELETE_ITEMS_SUFFIX}", targets.len())
                            };
                            state.request_delete_entries(targets, label, shift_down);
                            close_menu = true;
                        }
                    }
                    ContextTargetKind::Root | ContextTargetKind::Empty => {
                        let root_dir = state.root_path().map(ToOwned::to_owned);
                        let has_root = root_dir.is_some();

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_NEW_FILE).enabled(has_root),
                            "ctx_root_nf",
                        )
                        .clicked()
                            && let Some(dir) = root_dir.clone()
                        {
                            state.explorer.begin_inline_new_file(dir);
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_NEW_FOLDER).enabled(has_root),
                            "ctx_root_nd",
                        )
                        .clicked()
                            && let Some(dir) = root_dir.clone()
                        {
                            state.explorer.begin_inline_new_folder(dir);
                            close_menu = true;
                        }

                        if menu.target_kind == ContextTargetKind::Root
                            && let Some(dir) = root_dir.clone()
                        {
                            draw_menu_separator(ui);
                            if draw_menu_item(
                                ui,
                                MenuItemSpec::item(CONTEXT_OPEN_CONTAINING_FOLDER)
                                    .shortcut(SHORTCUT_OPEN_CONTAINING_FOLDER),
                                "ctx_root_reveal",
                            )
                            .clicked()
                            {
                                actions.push(UiAction::RevealInFileManager(dir));
                                close_menu = true;
                            }
                        }

                        if let Some(dir) = root_dir {
                            draw_menu_separator(ui);
                            if draw_menu_item(
                                ui,
                                MenuItemSpec::item(CONTEXT_PASTE)
                                    .shortcut(SHORTCUT_PASTE)
                                    .enabled(can_paste),
                                "ctx_root_paste",
                            )
                            .clicked()
                            {
                                state.paste_into_directory(&dir);
                                close_menu = true;
                            }
                        }

                        draw_menu_separator(ui);

                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_REFRESH).enabled(has_root),
                            "ctx_refresh",
                        )
                        .clicked()
                        {
                            state.refresh_explorer();
                            close_menu = true;
                        }
                        if draw_menu_item(
                            ui,
                            MenuItemSpec::item(CONTEXT_COLLAPSE_FOLDERS).enabled(has_root),
                            "ctx_collapse",
                        )
                        .clicked()
                        {
                            state.collapse_explorer();
                            close_menu = true;
                        }
                    }
                }
            });
        });

    ctx.data_mut(|d| d.insert_temp(size_id, area_resp.response.rect.size()));

    if is_open && (close_menu || should_dismiss_popup(ctx, area_resp.response.rect)) {
        state.menus.context_menu = None;
    }
}
