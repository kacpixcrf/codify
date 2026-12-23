use crate::constants::layout::{MENU_MIN_WIDTH, MENU_VIEWPORT_MARGIN};
use crate::editor::pairs;
use crate::i18n::en::{
    CONTEXT_COPY, CONTEXT_CUT, CONTEXT_PASTE, CONTEXT_REDO, CONTEXT_SELECT_ALL,
    CONTEXT_TOGGLE_LINE_COMMENT, CONTEXT_UNDO, SHORTCUT_COPY, SHORTCUT_CUT, SHORTCUT_PASTE,
    SHORTCUT_REDO, SHORTCUT_SELECT_ALL, SHORTCUT_TOGGLE_LINE_COMMENT, SHORTCUT_UNDO,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::menus::popup_menu::{
    MenuItemSpec, clamped_popup_pos_with_memory, draw_menu_item, draw_menu_separator, menu_frame,
    should_dismiss_popup,
};
use crate::utils::fade::{animate_overlay_fade, resolve_overlay_snapshot};
use egui::{Id, Order};

pub fn show_editor_context_menu(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let fade_id = Id::unique("codify_editor_context_menu_fade");
    let snap_id = Id::unique("codify_editor_context_menu_snap");
    let size_id = Id::unique("codify_editor_context_menu_size");
    if state.modal.is_open() {
        animate_overlay_fade(ctx, fade_id, false);
        resolve_overlay_snapshot::<crate::state::menus::EditorContextMenuState>(
            ctx,
            snap_id,
            None,
            0.0,
        );
        return;
    }
    let is_open = state.menus.editor_context_menu.is_some();
    let fade = animate_overlay_fade(ctx, fade_id, is_open);
    let Some(menu) =
        resolve_overlay_snapshot(ctx, snap_id, state.menus.editor_context_menu.as_ref(), fade)
    else {
        return;
    };

    let (can_undo, can_redo, can_toggle_comment) = state
        .tabs
        .active_tab()
        .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
        .map(|tab| {
            (
                tab.buffer.can_undo(),
                tab.buffer.can_redo(),
                pairs::comment_tokens(tab.language).is_some(),
            )
        })
        .unwrap_or((false, false, false));

    let clamped_pos = clamped_popup_pos_with_memory(ctx, size_id, menu.position);
    let mut close_menu = false;

    let area_resp = egui::Area::new(Id::unique("codify_editor_context_menu"))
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
                    MenuItemSpec::item(CONTEXT_UNDO)
                        .shortcut(SHORTCUT_UNDO)
                        .enabled(can_undo),
                    "ed_ctx_undo",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorUndo);
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_REDO)
                        .shortcut(SHORTCUT_REDO)
                        .enabled(can_redo),
                    "ed_ctx_redo",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorRedo);
                    close_menu = true;
                }

                draw_menu_separator(ui);

                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_CUT).shortcut(SHORTCUT_CUT),
                    "ed_ctx_cut",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorCut);
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_COPY).shortcut(SHORTCUT_COPY),
                    "ed_ctx_copy",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorCopy);
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_PASTE).shortcut(SHORTCUT_PASTE),
                    "ed_ctx_paste",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorPaste);
                    close_menu = true;
                }

                draw_menu_separator(ui);

                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_TOGGLE_LINE_COMMENT)
                        .shortcut(SHORTCUT_TOGGLE_LINE_COMMENT)
                        .enabled(can_toggle_comment),
                    "ed_ctx_comment",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorToggleLineComment);
                    close_menu = true;
                }
                if draw_menu_item(
                    ui,
                    MenuItemSpec::item(CONTEXT_SELECT_ALL).shortcut(SHORTCUT_SELECT_ALL),
                    "ed_ctx_select_all",
                )
                .clicked()
                {
                    actions.push(UiAction::EditorSelectAll);
                    close_menu = true;
                }
            });
        });

    ctx.data_mut(|d| d.insert_temp(size_id, area_resp.response.rect.size()));

    if is_open && (close_menu || should_dismiss_popup(ctx, area_resp.response.rect)) {
        state.menus.editor_context_menu = None;
    }
}
