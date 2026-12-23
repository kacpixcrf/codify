use crate::constants::layout::{
    DIVIDER_THICKNESS, RESIZE_HANDLE_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::theme::colors::palette;
use crate::utils::fade::animate_hover_fade;
use egui::{CursorIcon, Pos2, Rect, Sense};

pub fn show_sidebar_resizer(
    ctx: &egui::Context,
    activity_bar_right_x: f32,
    sidebar_right_x: f32,
    content_top: f32,
    content_bottom: f32,
    interactive: bool,
    state: &mut WorkspaceState,
) {
    let divider_left = (sidebar_right_x - DIVIDER_THICKNESS).max(activity_bar_right_x);
    let divider_rect = Rect::from_min_max(
        Pos2::new(divider_left, content_top),
        Pos2::new(sidebar_right_x, content_bottom),
    );
    let hit_rect = Rect::from_min_max(
        Pos2::new(sidebar_right_x - RESIZE_HANDLE_WIDTH * 0.5, content_top),
        Pos2::new(sidebar_right_x + RESIZE_HANDLE_WIDTH * 0.5, content_bottom),
    );

    let overlay_blocked = !interactive || state.modal.is_open() || state.menus.is_any_open();
    let color = if overlay_blocked {
        state.is_dragging_sidebar = false;
        palette().solid_divider()
    } else {
        let mut computed_color = palette().solid_divider();
        let area = egui::Area::new(egui::Id::unique("codify_sidebar_resizer"))
            .order(egui::Order::Middle)
            .interactable(true)
            .fade_in(false)
            .fixed_pos(hit_rect.min)
            .default_size(hit_rect.size());

        area.show(ctx, |ui| {
            let (_, response) = ui.allocate_exact_size(hit_rect.size(), Sense::drag());

            if response.hovered() || response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }

            if response.drag_started() {
                state.is_dragging_sidebar = true;
            }
            if response.dragged()
                && let Some(pointer) = ui.input(|input| input.pointer.latest_pos())
            {
                let width = pointer.x - activity_bar_right_x;
                state.set_sidebar_width(width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH));
            }
            if response.drag_stopped() {
                state.is_dragging_sidebar = false;
                state.flush_session_now();
            }

            let hover_fade = animate_hover_fade(
                ui.ctx(),
                ui.make_persistent_id("sidebar_resizer_hover"),
                response.hovered() && !state.is_dragging_sidebar,
            );
            let active_fade = animate_hover_fade(
                ui.ctx(),
                ui.make_persistent_id("sidebar_resizer_active"),
                state.is_dragging_sidebar,
            );
            let hovered_or_base =
                palette().solid_divider().lerp_to_gamma(palette().bg_resize_hover, hover_fade);
            computed_color = hovered_or_base.lerp_to_gamma(palette().bg_resize_active, active_fade);
        });
        computed_color
    };

    if divider_rect.width() > 0.0 {
        let divider_layer = egui::LayerId::new(
            egui::Order::Background,
            egui::Id::unique("codify_sidebar_divider"),
        );
        ctx.layer_painter(divider_layer)
            .rect_filled(divider_rect, 0.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::editor::FONT_SIZE_UI;
    use crate::constants::layout::{
        ACTIVITY_BAR_WIDTH, SIDEBAR_DEFAULT_WIDTH, TITLEBAR_HEIGHT, WINDOW_DEFAULT_HEIGHT,
        WINDOW_DEFAULT_WIDTH,
    };
    use crate::models::settings::ThemeMode;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::{RawInput, Shape, Vec2};

    fn render_divider(sidebar_right_x: f32, interactive: bool) -> Rect {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);
        let mut state = WorkspaceState::default();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
            )),
            ..Default::default()
        };
        let mut divider_rect = Rect::NOTHING;
        let mut out = ctx.run_ui(raw, |ui| {
            let c = ui.ctx().clone();
            show_sidebar_resizer(
                &c,
                ACTIVITY_BAR_WIDTH,
                sidebar_right_x,
                TITLEBAR_HEIGHT,
                WINDOW_DEFAULT_HEIGHT,
                interactive,
                &mut state,
            );
        });
        for clipped in &out.shapes {
            if let Shape::Rect(rect_shape) = &clipped.shape
                && rect_shape.fill == palette().solid_divider()
            {
                divider_rect = rect_shape.rect;
            }
        }
        out.textures_delta.clear();
        divider_rect
    }

    #[test]
    fn sidebar_resizer_keeps_consistent_width_and_edge_while_sliding_and_settled() {
        let mid_x = ACTIVITY_BAR_WIDTH + SIDEBAR_DEFAULT_WIDTH * 0.5;
        let full_x = ACTIVITY_BAR_WIDTH + SIDEBAR_DEFAULT_WIDTH;

        let sliding = render_divider(mid_x, false);
        let settled = render_divider(full_x, true);

        assert!((sliding.width() - DIVIDER_THICKNESS).abs() < 0.1);
        assert!((settled.width() - DIVIDER_THICKNESS).abs() < 0.1);
        assert!((sliding.right() - mid_x).abs() < 0.1);
        assert!((settled.right() - full_x).abs() < 0.1);
    }

    #[test]
    fn sidebar_resizer_does_not_overlap_activity_bar_divider() {
        let near_edge = render_divider(ACTIVITY_BAR_WIDTH + 1.0, false);
        assert!(near_edge.left() >= ACTIVITY_BAR_WIDTH - 0.01);
        assert!((near_edge.right() - (ACTIVITY_BAR_WIDTH + 1.0)).abs() < 0.1);
    }

    #[test]
    fn sidebar_divider_renders_above_panels_and_below_middle_modals() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);
        let mut state = WorkspaceState::default();
        let panel_fill = palette().bg_sidebar;
        let divider_fill = palette().solid_divider();
        let modal_fill = palette().bg_modal;
        let mut out = egui::FullOutput::default();
        for _ in 0..2 {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
                )),
                ..Default::default()
            };
            out = ctx.run_ui(raw, |ui| {
                let panel_resp = egui::Panel::left("test_panel")
                    .exact_size(SIDEBAR_DEFAULT_WIDTH)
                    .show_separator_line(false)
                    .frame(egui::Frame::new().fill(panel_fill))
                    .show(ui, |ui| {
                        ui.allocate_exact_size(
                            Vec2::new(SIDEBAR_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
                            Sense::empty(),
                        );
                    });
                let c = ui.ctx().clone();
                show_sidebar_resizer(
                    &c,
                    ACTIVITY_BAR_WIDTH,
                    panel_resp.response.rect.right(),
                    TITLEBAR_HEIGHT,
                    WINDOW_DEFAULT_HEIGHT,
                    false,
                    &mut state,
                );
                let modal_resp = egui::Area::new(egui::Id::unique("test_modal"))
                    .order(egui::Order::Middle)
                    .fade_in(false)
                    .fixed_pos(Pos2::new(64.0, 64.0))
                    .default_size(Vec2::new(256.0, 128.0))
                    .show(&c, |ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(256.0, 128.0), Sense::empty());
                        ui.painter().rect_filled(rect, 0.0, modal_fill);
                    });
                c.move_to_top(modal_resp.response.layer_id);
            });
            out.textures_delta.clear();
        }

        let mut panel_idx = None;
        let mut divider_idx = None;
        let mut modal_idx = None;
        for (idx, clipped) in out.shapes.iter().enumerate() {
            if let Shape::Rect(rect_shape) = &clipped.shape {
                if rect_shape.fill == panel_fill {
                    panel_idx = Some(idx);
                } else if rect_shape.fill == divider_fill {
                    divider_idx = Some(idx);
                } else if rect_shape.fill == modal_fill {
                    modal_idx = Some(idx);
                }
            }
        }
        out.textures_delta.clear();

        assert!(panel_idx.is_some(), "missing panel rect");
        assert!(divider_idx.is_some(), "missing divider rect");
        assert!(modal_idx.is_some(), "missing modal rect");
        let (Some(panel_i), Some(divider_i), Some(modal_i)) = (panel_idx, divider_idx, modal_idx)
        else {
            unreachable!();
        };
        assert!(panel_i < divider_i);
        assert!(divider_i < modal_i);
    }
}
