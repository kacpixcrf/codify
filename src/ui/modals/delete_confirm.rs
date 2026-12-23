use crate::i18n::en::{
    BUTTON_CANCEL, BUTTON_DELETE_PERMANENTLY, BUTTON_MOVE_TO_TRASH,
    MODAL_PERMANENT_DELETE_DETAIL, MODAL_PERMANENT_DELETE_TITLE_PREFIX,
    MODAL_PERMANENT_DELETE_TITLE_SUFFIX, MODAL_TRASH_DETAIL, MODAL_TRASH_TITLE_PREFIX,
    MODAL_TRASH_TITLE_SUFFIX,
};
use crate::state::modal::ActiveModal;
use crate::state::workspace::WorkspaceState;
use crate::ui::modals::{ModalCardSpec, ModalFrameState, show_centered_modal_card};

pub fn show_delete_confirm_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    target_name: &str,
    permanent: bool,
    focused_button: usize,
    frame: &ModalFrameState,
) {
    let (title, detail, confirm_label) = if permanent {
        (
            format!(
                "{MODAL_PERMANENT_DELETE_TITLE_PREFIX} {target_name}{MODAL_PERMANENT_DELETE_TITLE_SUFFIX}"
            ),
            MODAL_PERMANENT_DELETE_DETAIL,
            BUTTON_DELETE_PERMANENTLY,
        )
    } else {
        (
            format!("{MODAL_TRASH_TITLE_PREFIX} {target_name} {MODAL_TRASH_TITLE_SUFFIX}"),
            MODAL_TRASH_DETAIL,
            BUTTON_MOVE_TO_TRASH,
        )
    };

    let buttons = [(confirm_label, 0), (BUTTON_CANCEL, 1)];
    let spec = ModalCardSpec {
        id: "codify_delete_confirm_modal",
        title: &title,
        body: detail,
        detail: None,
        buttons: &buttons,
        focused_button,
    };
    let mut chosen = show_centered_modal_card(ctx, &spec, frame);

    if !frame.interactive {
        return;
    }

    if chosen.is_none() {
        if frame.esc_pressed {
            chosen = Some(1);
        } else if frame.enter_pressed {
            chosen = Some(focused_button);
        }
    }

    if let Some(choice_idx) = chosen {
        if choice_idx == 0 {
            state.confirm_delete_modal();
        } else {
            state.modal = ActiveModal::None;
        }
    }
}
