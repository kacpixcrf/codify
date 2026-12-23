use crate::constants::icons::ICON_SIZE_FILE;
use crate::constants::layout::{
    CORNER_RADIUS_SM, INLINE_INPUT_MIN_WIDTH, SPACING_SM, SPACING_XS, SPACING_XXS,
    TREE_BASE_INDENT, TREE_DEPTH_INDENT,
};
use crate::i18n::en::{PLACEHOLDER_NEW_FILE, PLACEHOLDER_NEW_FOLDER};
use crate::models::editor::FileIconKind;
use crate::models::explorer::{InlineInputMode, InlineInputState};
use crate::ui::icons::files::file_icon_image;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::utils::file_language::detect_file_icon_kind;
use crate::utils::path::extract_file_stem;
use egui::{
    CornerRadius, Frame, Key, Margin, Modifiers, RichText, Stroke, TextEdit, text::CCursorRange,
};

pub enum InlineInputOutcome {
    None,
    Commit,
    Cancel,
}

pub fn show_inline_explorer_input(
    ui: &mut egui::Ui,
    input: &mut InlineInputState,
    depth: usize,
) -> InlineInputOutcome {
    let mut outcome = InlineInputOutcome::None;
    let indent = TREE_BASE_INDENT + (depth as f32) * TREE_DEPTH_INDENT;

    ui.horizontal(|ui| {
        ui.add_space(indent);
        if input.mode == InlineInputMode::NewFile {
            ui.add_space(SPACING_SM);
        }
        if input.is_dir || input.mode == InlineInputMode::NewFolder {
            ui.add(ui_icon_image(
                UiIcon::OpenFolder,
                ICON_SIZE_FILE,
                palette().text_secondary,
            ));
        } else {
            let kind = if input.value.is_empty() {
                FileIconKind::Generic
            } else {
                detect_file_icon_kind(&input.value)
            };
            ui.add(file_icon_image(kind, ICON_SIZE_FILE));
        }
        ui.add_space(SPACING_XS);

        let hint = match input.mode {
            InlineInputMode::NewFile => PLACEHOLDER_NEW_FILE,
            InlineInputMode::NewFolder => PLACEHOLDER_NEW_FOLDER,
            InlineInputMode::Rename => "",
        };

        Frame::new()
            .fill(palette().bg_input_focus)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(CORNER_RADIUS_SM))
            .inner_margin(Margin::symmetric(SPACING_XS as i8, SPACING_XXS as i8))
            .show(ui, |ui| {
                let mut output = TextEdit::singleline(&mut input.value)
                    .desired_width((ui.available_width() - SPACING_SM).max(INLINE_INPUT_MIN_WIDTH))
                    .frame(Frame::NONE)
                    .hint_text(RichText::new(hint).color(palette().text_muted))
                    .show(ui);

                if input.focus_requested {
                    output.response.request_focus();
                    if input.select_stem {
                        let (start, end) = extract_file_stem(&input.value);
                        output.state.cursor.set_char_range(Some(CCursorRange::two(
                            egui::text::CCursor::new(start),
                            egui::text::CCursor::new(end),
                        )));
                        output.state.store(ui.ctx(), output.response.id);
                    }
                    input.focus_requested = false;
                }

                let esc_pressed = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                let enter_pressed = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));

                if esc_pressed {
                    outcome = InlineInputOutcome::Cancel;
                } else if enter_pressed {
                    outcome = InlineInputOutcome::Commit;
                } else if output.response.lost_focus() {
                    if input.value.trim().is_empty() {
                        outcome = InlineInputOutcome::Cancel;
                    } else {
                        outcome = InlineInputOutcome::Commit;
                    }
                }
            });
    });

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput};

    fn make_raw_key_input(key: Key) -> RawInput {
        RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..RawInput::default()
        }
    }

    #[test]
    fn enter_and_escape_are_consumed_by_inline_input() {
        let ctx = egui::Context::default();
        let mut input = InlineInputState {
            mode: InlineInputMode::NewFile,
            parent_dir: "/tmp".to_owned(),
            target_path: None,
            value: "test.js".to_owned(),
            focus_requested: true,
            select_stem: false,
            is_dir: false,
        };

        let mut out = ctx.run_ui(RawInput::default(), |ui| {
            let _ = show_inline_explorer_input(ui, &mut input, 0);
        });
        out.textures_delta.clear();

        let mut commit_outcome = InlineInputOutcome::None;
        let mut enter_still_present = true;
        let mut out = ctx.run_ui(make_raw_key_input(Key::Enter), |ui| {
            commit_outcome = show_inline_explorer_input(ui, &mut input, 0);
            enter_still_present = ui.input(|i| i.key_pressed(Key::Enter));
        });
        out.textures_delta.clear();
        assert!(matches!(commit_outcome, InlineInputOutcome::Commit));
        assert!(!enter_still_present);

        let mut cancel_outcome = InlineInputOutcome::None;
        let mut esc_still_present = true;
        let mut out = ctx.run_ui(make_raw_key_input(Key::Escape), |ui| {
            cancel_outcome = show_inline_explorer_input(ui, &mut input, 0);
            esc_still_present = ui.input(|i| i.key_pressed(Key::Escape));
        });
        out.textures_delta.clear();
        assert!(matches!(cancel_outcome, InlineInputOutcome::Cancel));
        assert!(!esc_still_present);
    }
}
