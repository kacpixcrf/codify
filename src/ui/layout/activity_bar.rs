use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::icons::ICON_SIZE_ACTIVITY_BAR;
use crate::constants::layout::{
    ACTIVITY_BAR_WIDTH, CORNER_RADIUS_SM, DIVIDER_THICKNESS, SHADOW_MENU_BLUR, SPACING_MD,
    SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN,
};
use crate::i18n::en::{TOOLTIP_AGENT, TOOLTIP_EXPLORER, TOOLTIP_SETTINGS};
use crate::models::explorer::ActivityTab;
use crate::state::workspace::WorkspaceState;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{menu_shadow, window_corner_radius};
use crate::utils::fade::animate_hover_fade;
use egui::{
    Align, CornerRadius, FontId, Frame, Layout, Margin, Order, Pos2, Rect, Sense, Stroke, Vec2,
};

pub fn show_activity_bar(ui: &mut egui::Ui, state: &mut WorkspaceState) -> Rect {
    let overlay_blocked = state.modal.is_open() || state.menus.is_any_open();
    let bottom_radius = window_corner_radius(state.is_maximized);
    let response = egui::Panel::left("codify_activity_bar")
        .exact_size(ACTIVITY_BAR_WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette().bg_sidebar)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: bottom_radius,
                    se: 0,
                })
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| {
            let explorer_active =
                state.sidebar_visible && state.activity_tab == ActivityTab::Explorer;
            let explorer_resp = draw_activity_tab_button(
                ui,
                "activity_tab_explorer",
                UiIcon::Explorer,
                TOOLTIP_EXPLORER,
                explorer_active,
                true,
                overlay_blocked,
            );
            if !overlay_blocked && explorer_resp.clicked() {
                state.toggle_activity_tab(ActivityTab::Explorer);
            }

            let agent_active = state.sidebar_visible && state.activity_tab == ActivityTab::Agent;
            let agent_resp = draw_activity_tab_button(
                ui,
                "activity_tab_agent",
                UiIcon::Agent,
                TOOLTIP_AGENT,
                agent_active,
                true,
                overlay_blocked,
            );
            if !overlay_blocked && agent_resp.clicked() {
                state.toggle_activity_tab(ActivityTab::Agent);
            }

            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                let settings_resp = draw_activity_tab_button(
                    ui,
                    "activity_action_settings",
                    UiIcon::Settings,
                    TOOLTIP_SETTINGS,
                    false,
                    false,
                    overlay_blocked,
                );
                if !overlay_blocked && settings_resp.clicked() {
                    state.open_settings_modal();
                }
            });
        });

    let rect = response.response.rect;
    let divider_rect = Rect::from_min_max(
        Pos2::new(rect.right() - DIVIDER_THICKNESS, rect.top()),
        Pos2::new(rect.right(), rect.bottom()),
    );
    ui.painter()
        .rect_filled(divider_rect, 0.0, palette().solid_divider());
    rect
}

fn draw_activity_tab_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: UiIcon,
    tooltip: &str,
    is_active: bool,
    show_indicator: bool,
    blocked: bool,
) -> egui::Response {
    let sense = if blocked {
        Sense::empty()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ACTIVITY_BAR_WIDTH), sense);
    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id((id_salt, "hover")),
        !blocked && response.hovered(),
    );
    let active_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id((id_salt, "active")),
        show_indicator && is_active,
    );

    if show_indicator && active_fade > 0.0 {
        let indicator = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top()),
            Pos2::new(rect.left() + DIVIDER_THICKNESS, rect.bottom()),
        );
        let indicator_color = palette().text_primary.gamma_multiply(active_fade);
        ui.painter().rect_filled(indicator, 0.0, indicator_color);
    }

    let base_tint = palette().text_muted.lerp_to_gamma(palette().text_bright, hover_fade);
    let tint = base_tint.lerp_to_gamma(palette().text_bright, active_fade);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE_ACTIVITY_BAR));
    ui_icon_image(icon, ICON_SIZE_ACTIVITY_BAR, tint).paint_at(ui, icon_rect);

    let tooltip_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id((id_salt, "tooltip")),
        !blocked && response.hovered(),
    );
    if tooltip_fade > 0.0 {
        draw_right_slide_tooltip(ui.ctx(), id_salt, rect, tooltip, tooltip_fade);
    }

    response
}

fn draw_right_slide_tooltip(
    ctx: &egui::Context,
    id_salt: &str,
    anchor_rect: Rect,
    text: &str,
    fade: f32,
) {
    let eased = 1.0 - (1.0 - fade).powi(3);
    let font_id = FontId::proportional(FONT_SIZE_UI);
    let text_color = palette().text_bright;
    let galley = ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font_id, text_color));
    let tooltip_size = Vec2::new(
        galley.size().x + SPACING_SM * 2.0,
        galley.size().y + SPACING_XS * 2.0,
    );

    let screen = ctx.content_rect();
    let target_x = anchor_rect.right() + SPACING_SM;
    let animated_x = target_x - SPACING_MD * (1.0 - eased);
    let max_y = (screen.bottom() - tooltip_size.y - SPACING_XS).max(screen.top() + SPACING_XS);
    let y = (anchor_rect.center().y - tooltip_size.y * 0.5).clamp(screen.top() + SPACING_XS, max_y);
    let tooltip_pos = Pos2::new(animated_x, y);

    let shadow_pad = SHADOW_MENU_BLUR as f32;
    let clip_rect = Rect::from_min_max(
        Pos2::new(anchor_rect.right(), y - shadow_pad),
        Pos2::new(
            (target_x + tooltip_size.x + shadow_pad).min(screen.right()),
            y + tooltip_size.y + shadow_pad,
        ),
    );

    let area_id = egui::Id::unique(("codify_activity_tooltip", id_salt));
    let tooltip_resp = egui::Area::new(area_id)
        .order(Order::Tooltip)
        .interactable(false)
        .constrain(false)
        .fade_in(false)
        .fixed_pos(tooltip_pos)
        .default_size(tooltip_size)
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            ui.set_clip_rect(clip_rect);
            let tooltip_rect = Rect::from_min_size(tooltip_pos, tooltip_size);
            let corner_radius = CornerRadius::same(CORNER_RADIUS_SM);
            let painter = ui.painter();
            painter.add(menu_shadow().as_shape(tooltip_rect, corner_radius));
            painter.rect(
                tooltip_rect,
                corner_radius,
                palette().bg_menu,
                Stroke::new(STROKE_WIDTH_THIN, palette().bg_divider),
                egui::StrokeKind::Inside,
            );
            let text_pos = Pos2::new(tooltip_rect.left() + SPACING_SM, tooltip_rect.top() + SPACING_XS);
            painter.galley(text_pos, galley, text_color);
        });
    ctx.move_to_top(tooltip_resp.response.layer_id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::layout::{WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH};
    use crate::ui::icons::register_image_loaders;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::{Event, RawInput};

    #[test]
    fn activity_bar_tooltip_slides_out_to_the_right_on_hover() {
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

        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT);
        let explorer_center = Pos2::new(ACTIVITY_BAR_WIDTH * 0.5, ACTIVITY_BAR_WIDTH * 0.5);
        let mut time = 0.0;
        let mut positions = Vec::new();

        for step in 0..14 {
            time += 1.0 / 64.0;
            let events = if step == 1 {
                vec![Event::PointerMoved(explorer_center)]
            } else {
                Vec::new()
            };
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let _ = show_activity_bar(ui, &mut state);
            });
            for clipped in &out.shapes {
                if let egui::Shape::Text(text_shape) = &clipped.shape
                    && text_shape.galley.text() == TOOLTIP_EXPLORER
                {
                    positions.push(text_shape.pos);
                }
            }
            out.textures_delta.clear();
        }

        assert!(positions.len() >= 2);
        let first = positions[0];
        let last = positions[positions.len() - 1];
        assert!(last.x > first.x);
        assert!(last.x >= ACTIVITY_BAR_WIDTH + SPACING_SM);
        assert!((last.y - first.y).abs() < 1.0);
        assert!(last.y >= 0.0 && last.y <= ACTIVITY_BAR_WIDTH);
    }
}
