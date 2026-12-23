use crate::ui::theme::colors::palette;
use egui::{Align, Frame, Layout, Margin, Pos2, Rect, Stroke, UiBuilder};

pub fn show_sliding_sidebar_panel<F>(
    ui: &mut egui::Ui,
    id: &'static str,
    full_width: f32,
    visual_width: f32,
    add_contents: F,
) -> Rect
where
    F: FnOnce(&mut egui::Ui),
{
    let is_sliding = visual_width < full_width - 0.5;
    let panel_response = egui::Panel::left(id)
        .exact_size(visual_width)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette().bg_sidebar)
                .stroke(Stroke::NONE)
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| {
            let outer_rect = ui.max_rect();
            let shifted_rect = if is_sliding {
                Rect::from_min_max(
                    Pos2::new(outer_rect.right() - full_width, outer_rect.top()),
                    Pos2::new(outer_rect.right(), outer_rect.bottom()),
                )
            } else {
                outer_rect
            };
            let mut child = ui.new_child(
                UiBuilder::new()
                    .id_salt("codify_sidebar_content")
                    .max_rect(shifted_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            if is_sliding {
                child.shrink_clip_rect(outer_rect);
                child.set_width(full_width);
            }
            add_contents(&mut child);
        });

    panel_response.response.rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::editor::FONT_SIZE_UI;
    use crate::constants::layout::{SIDEBAR_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH};
    use crate::models::settings::ThemeMode;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::{RawInput, Vec2};

    #[test]
    fn sliding_sidebar_keeps_full_content_width_and_clips_to_visual_width() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);

        let full_w = SIDEBAR_DEFAULT_WIDTH;
        let visual_w = full_w * 0.5;
        let mut inner_available_w = 0.0_f32;
        let mut returned_rect = Rect::NOTHING;

        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            returned_rect = show_sliding_sidebar_panel(
                ui,
                "test_sliding_sidebar",
                full_w,
                visual_w,
                |ui| {
                    inner_available_w = ui.available_width();
                },
            );
        });
        out.textures_delta.clear();

        assert!((returned_rect.width() - visual_w).abs() < 1.0);
        assert!((inner_available_w - full_w).abs() < 1.0);
    }

    #[test]
    fn sliding_sidebar_does_not_jump_at_end_of_slide() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);

        let full_w = SIDEBAR_DEFAULT_WIDTH;
        let run_frame = |visual_w: f32| {
            let mut inner_left = 0.0_f32;
            let mut inner_w = 0.0_f32;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                show_sliding_sidebar_panel(ui, "test_slide_end", full_w, visual_w, |ui| {
                    inner_left = ui.max_rect().left();
                    inner_w = ui.available_width();
                });
            });
            out.textures_delta.clear();
            (inner_left, inner_w)
        };

        let (prev_left, prev_w) = run_frame(full_w - 1.0);
        let (settled_left, settled_w) = run_frame(full_w);

        assert!((settled_left - prev_left - 1.0).abs() < 0.1);
        assert!((prev_w - full_w).abs() < 0.1);
        assert!((settled_w - full_w).abs() < 0.1);
    }

    #[test]
    fn sliding_sidebar_preserves_scroll_offset_across_hide_and_show() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);

        let full_w = SIDEBAR_DEFAULT_WIDTH;
        let scroll_content_h = 1024.0;
        let mut time = 0.0_f64;
        let mut run_frame = |visual_w: Option<f32>, events: Vec<egui::Event>| {
            time += 1.0 / 64.0;
            let mut offset_y = None;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
                )),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                if let Some(w) = visual_w {
                    show_sliding_sidebar_panel(ui, "test_scroll_persist", full_w, w, |ui| {
                        let output = egui::ScrollArea::vertical()
                            .id_salt("test_scroll_area")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.allocate_exact_size(
                                    Vec2::new(full_w, scroll_content_h),
                                    egui::Sense::hover(),
                                );
                            });
                        offset_y = Some(output.state.clamped_offset().y);
                    });
                }
            });
            out.textures_delta.clear();
            offset_y
        };

        let _ = run_frame(Some(full_w), Vec::new());
        let wheel_events = vec![
            egui::Event::PointerMoved(Pos2::new(full_w * 0.5, 128.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -128.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_frame(Some(full_w), wheel_events);
        let mut settled_offset = 0.0_f32;
        for _ in 0..32 {
            settled_offset = run_frame(Some(full_w), Vec::new()).unwrap_or(0.0);
        }
        assert!(settled_offset > 0.0);

        let closing_mid = run_frame(Some(full_w * 0.5), Vec::new()).unwrap_or(-1.0);
        let closing_end = run_frame(Some(64.0), Vec::new()).unwrap_or(-1.0);
        assert!((closing_mid - settled_offset).abs() < 0.1);
        assert!((closing_end - settled_offset).abs() < 0.1);

        assert!(run_frame(None, Vec::new()).is_none());

        let opening_start = run_frame(Some(64.0), Vec::new()).unwrap_or(-1.0);
        let opening_mid = run_frame(Some(full_w * 0.5), Vec::new()).unwrap_or(-1.0);
        let reopened_offset = run_frame(Some(full_w), Vec::new()).unwrap_or(-1.0);
        assert!((opening_start - settled_offset).abs() < 0.1);
        assert!((opening_mid - settled_offset).abs() < 0.1);
        assert!((reopened_offset - settled_offset).abs() < 0.1);
    }
}
