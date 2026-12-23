use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{CORNER_RADIUS_SM, SPACING_SM, SPACING_XS, TITLEBAR_HEIGHT};
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::utils::fade::animate_hover_fade;
use egui::{Align, CornerRadius, Label, Layout, Rect, RichText, Sense, Vec2};

pub fn show_sidebar_header(
    ui: &mut egui::Ui,
    title: &str,
    more_tooltip: Option<&str>,
) -> bool {
    let width = ui.available_width();
    let (header_rect, _) =
        ui.allocate_exact_size(Vec2::new(width, TITLEBAR_HEIGHT), Sense::hover());

    let mut header_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(header_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    header_ui.add_space(SPACING_SM);
    header_ui.add(
        Label::new(RichText::new(title).color(palette().text_secondary))
            .selectable(false)
            .truncate(),
    );

    let Some(tooltip) = more_tooltip else {
        return false;
    };

    let mut more_clicked = false;
    header_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(SPACING_XS);
        let size = Vec2::splat(TITLEBAR_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let response = response.on_hover_text(tooltip);
        let hover_fade = animate_hover_fade(
            ui.ctx(),
            ui.make_persistent_id(("sidebar_header_more", title)),
            response.hovered(),
        );
        if hover_fade > 0.0 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(CORNER_RADIUS_SM),
                palette().bg_hover.gamma_multiply(hover_fade),
            );
        }
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE_UI));
        ui_icon_image(UiIcon::More, ICON_SIZE_UI, palette().text_primary).paint_at(ui, icon_rect);
        more_clicked = response.clicked();
    });
    more_clicked
}
