use crate::i18n::en::{
    BUTTON_CANCEL, BUTTON_DONT_SAVE, BUTTON_SAVE, MODAL_UNSAVED_PROMPT_PREFIX,
    MODAL_UNSAVED_PROMPT_SUFFIX, MODAL_UNSAVED_TITLE,
};
use crate::state::workspace::{UnsavedChoice, WorkspaceState};
use crate::ui::actions::UiAction;
use crate::ui::modals::{ModalCardSpec, ModalFrameState, show_centered_modal_card};

pub fn show_unsaved_changes_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    file_name: &str,
    focused_button: usize,
    frame: &ModalFrameState,
    actions: &mut Vec<UiAction>,
) {
    let prompt = format!("{MODAL_UNSAVED_PROMPT_PREFIX} {file_name}{MODAL_UNSAVED_PROMPT_SUFFIX}");
    let buttons = [
        (BUTTON_SAVE, 0),
        (BUTTON_DONT_SAVE, 1),
        (BUTTON_CANCEL, 2),
    ];
    let spec = ModalCardSpec {
        id: "codify_unsaved_changes_modal",
        title: MODAL_UNSAVED_TITLE,
        body: &prompt,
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
            chosen = Some(2);
        } else if frame.enter_pressed {
            chosen = Some(focused_button);
        }
    }

    if let Some(choice_idx) = chosen {
        let choice = match choice_idx {
            0 => UnsavedChoice::Save,
            1 => UnsavedChoice::DontSave,
            _ => UnsavedChoice::Cancel,
        };
        if let Some(save_as_req) = state.resolve_unsaved_modal(choice) {
            actions.push(UiAction::SpawnSaveAs(save_as_req));
        }
    }
}
