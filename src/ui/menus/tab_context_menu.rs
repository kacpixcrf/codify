use crate::constants::layout::{MENU_MIN_WIDTH, MENU_VIEWPORT_MARGIN};
use crate::i18n::en::{
    CONTEXT_CLOSE_ALL_TABS, CONTEXT_CLOSE_OTHER_TABS, CONTEXT_CLOSE_TAB,
    CONTEXT_CLOSE_TABS_TO_RIGHT, CONTEXT_COPY_PATH, CONTEXT_COPY_RELATIVE_PATH,
    CONTEXT_OPEN_CONTAINING_FOLDER, SHORTCUT_CLOSE_EDITOR,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::menus::popup_menu::{
    MenuItemSpec, clamped_popup_pos_with_memory, draw_menu_item, draw_menu_separator, menu_frame,
    should_dismiss_popup,
};
use crate::utils::fade::{animate_overlay_fade, resolve_overlay_snapshot};
use egui::{Id, Order};

pub fn show_tab_context_menu(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let fade_id = Id::unique("codify_tab_context_menu_fade");
    let snap_id = Id::unique("codify_tab_context_menu_snap");
    let size_id = Id::unique("codify_tab_context_menu_size");
    if state.modal.is_open() {
        animate_overlay_fade(ctx, fade_id, false);
        resolve_overlay_snapshot::<crate::state::menus::TabContextMenuState>(
            ctx,
            snap_id,
            None,
            0.0,
        );
        return;
    }
    let is_open = state.menus.tab_context_menu.is_some();
    let fade = animate_overlay_fade(ctx, fade_id, is_open);
    let Some(menu) =
        resolve_overlay_snapshot(ctx, snap_id, state.menus.tab_context_menu.as_ref(), fade)
    else {
        return;
    };

    let tab_index = menu.tab_index;
    let tab_count = state.tabs.tabs.len();
    let has_others = tab_count > 1 && tab_index < tab_count;
    let has_right = tab_index + 1 < tab_count;
    let file_path = state
        .tabs
        .tabs
        .get(tab_index)
        .and_then(|tab| tab.file_path())
        .map(ToOwned::to_owned);
    let has_path = file_path.is_some();

    let clamped_pos = clamped_popup_pos_with_memory(ctx, size_id, menu.position);
    let mut close_menu = false;

    let area_resp = egui::Area::new(Id::unique("codify_tab_context_menu"))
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

                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_CLOSE_TAB)
                        .shortcut(SHORTCUT_CLOSE_EDITOR)
                        .enabled(tab_index < tab_count),
                    "tab_ctx_close",
                )
                .clicked()
                {
                    actions.push(UiAction::CloseEditorTab(tab_index));
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_CLOSE_OTHER_TABS).enabled(has_others),
                    "tab_ctx_close_others",
                )
                .clicked()
                {
                    actions.push(UiAction::CloseOtherTabs(tab_index));
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_CLOSE_TABS_TO_RIGHT).enabled(has_right),
                    "tab_ctx_close_right",
                )
                .clicked()
                {
                    actions.push(UiAction::CloseTabsToRight(tab_index));
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_CLOSE_ALL_TABS).enabled(tab_count > 0),
                    "tab_ctx_close_all",
                )
                .clicked()
                {
                    actions.push(UiAction::CloseAllTabs);
                    close_menu = true;
                }

                draw_menu_separator(ui);

                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_COPY_PATH).enabled(has_path),
                    "tab_ctx_copy_path",
                )
                .clicked()
                    && let Some(path) = &file_path
                {
                    actions.push(UiAction::CopyPathToClipboard(path.clone()));
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_COPY_RELATIVE_PATH).enabled(has_path),
                    "tab_ctx_copy_rel_path",
                )
                .clicked()
                    && let Some(path) = &file_path
                {
                    actions.push(UiAction::CopyRelativePathToClipboard(path.clone()));
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_OPEN_CONTAINING_FOLDER).enabled(has_path),
                    "tab_ctx_reveal",
                )
                .clicked()
                    && let Some(path) = &file_path
                {
                    actions.push(UiAction::RevealInFileManager(path.clone()));
                    close_menu = true;
                }
            });
        });

    ctx.data_mut(|d| d.insert_temp(size_id, area_resp.response.rect.size()));

    if is_open && (close_menu || should_dismiss_popup(ctx, area_resp.response.rect)) {
        state.menus.tab_context_menu = None;
    }
}
