use crate::constants::editor::{FONT_SIZE_MODAL_HEADER, FONT_SIZE_SMALL, FONT_SIZE_UI};
use crate::constants::layout::{
    CORNER_RADIUS_MD, GO_TO_LINE_WIDTH, SPACING_MD, SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN,
    TITLEBAR_HEIGHT,
};
use crate::i18n::en::{GO_TO_LINE_HINT, GO_TO_LINE_PLACEHOLDER, GO_TO_LINE_TITLE};
use crate::state::modal::ActiveModal;
use crate::state::workspace::WorkspaceState;
use crate::ui::modals::ModalFrameState;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::modal_shadow;
use egui::{
    Align2, CornerRadius, FontId, Frame, Id, Key, Margin, Modifiers, Order, RichText, Stroke,
    TextEdit, Vec2,
};

pub fn show_go_to_line_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    frame: &ModalFrameState,
) {
    let area_id = Id::unique("codify_go_to_line_modal");
    let screen = ctx.content_rect();
    let max_width = (screen.width() - SPACING_MD * 2.0).max(GO_TO_LINE_WIDTH * 0.5);
    let width = GO_TO_LINE_WIDTH.min(max_width);
    let top_offset = (TITLEBAR_HEIGHT + SPACING_MD).min((screen.height() * 0.25).max(SPACING_MD));

    let mut close_modal = frame.backdrop_clicked;
    let mut submit = false;

    if frame.interactive {
        let (esc, enter) = ctx.input_mut(|input| {
            let esc = input.consume_key(Modifiers::NONE, Key::Escape);
            let enter = input.consume_key(Modifiers::NONE, Key::Enter);
            (esc, enter)
        });
        if esc {
            close_modal = true;
        } else if enter {
            submit = true;
        }
    }

    let area_resp = egui::Area::new(area_id)
        .order(Order::Foreground)
        .interactable(frame.interactive)
        .fade_in(false)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, top_offset))
        .show(ctx, |ui| {
            ui.set_opacity(frame.fade);
            Frame::new()
                .fill(palette().bg_modal)
                .stroke(Stroke::new(STROKE_WIDTH_THIN, palette().bg_divider))
                .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
                .shadow(modal_shadow())
                .inner_margin(Margin::same(SPACING_SM as i8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = SPACING_XS;

                    ui.label(
                        RichText::new(GO_TO_LINE_TITLE)
                            .size(FONT_SIZE_MODAL_HEADER)
                            .color(palette().text_bright),
                    );

                    let input_id = Id::unique("codify_go_to_line_input");
                    let edit_resp = ui.add(
                        TextEdit::singleline(&mut state.search.go_to_line_input)
                            .id(input_id)
                            .desired_width(f32::INFINITY)
                            .hint_text(GO_TO_LINE_PLACEHOLDER)
                            .font(FontId::proportional(FONT_SIZE_UI))
                            .margin(Margin::symmetric(SPACING_SM as i8, SPACING_XS as i8)),
                    );
                    if frame.interactive && (frame.just_opened || state.search.go_to_line_needs_focus)
                    {
                        edit_resp.request_focus();
                        state.search.go_to_line_needs_focus = false;
                    }
                    if edit_resp.changed() {
                        state.search.go_to_line_error = None;
                    }

                    if let Some(error) = &state.search.go_to_line_error {
                        ui.label(
                            RichText::new(error)
                                .size(FONT_SIZE_SMALL)
                                .color(palette().error_text),
                        );
                    } else {
                        ui.label(
                            RichText::new(GO_TO_LINE_HINT)
                                .size(FONT_SIZE_SMALL)
                                .color(palette().text_muted),
                        );
                    }
                });
        });

    ctx.data_mut(|d| d.insert_temp(area_id.with("sized"), true));
    ctx.move_to_top(area_resp.response.layer_id);

    if submit && frame.interactive {
        let _ = state.commit_go_to_line();
    } else if close_modal && frame.interactive {
        state.search.go_to_line_error = None;
        state.modal = ActiveModal::None;
    }
}
