use crate::constants::editor::{FONT_SIZE_SMALL, FONT_SIZE_UI};
use crate::constants::layout::{
    CORNER_RADIUS_MD, INLINE_INPUT_MIN_WIDTH, SPACING_MD, SPACING_SM, SPACING_XXS,
    STROKE_WIDTH_THIN, TOAST_ICON_SIZE, TOAST_PROGRESS_HEIGHT, TOAST_WIDTH,
};
use crate::models::toast::ToastKind;
use crate::state::workspace::WorkspaceState;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{bold_font, menu_shadow};
use egui::{
    CornerRadius, FontId, Frame, Margin, Order, Pos2, Rect, Sense, Stroke, Vec2,
    text::TextWrapping,
};

struct ToastSnapshot {
    id: u64,
    kind: ToastKind,
    title: String,
    description: String,
    progress: f32,
    slide: f32,
}

pub fn show_toasts(ctx: &egui::Context, state: &mut WorkspaceState) {
    if !state.settings.show_toasts || !state.toasts.has_active() {
        return;
    }

    let screen = ctx.content_rect();
    let pointer_pos = ctx.input(|input| input.pointer.hover_pos());
    let p = palette();

    let snapshots: Vec<ToastSnapshot> = state
        .toasts
        .items()
        .iter()
        .rev()
        .map(|item| ToastSnapshot {
            id: item.id,
            kind: item.kind,
            title: item.title.clone(),
            description: item.description.clone(),
            progress: item.progress_ratio(),
            slide: item.slide_progress,
        })
        .collect();

    let inner_text_width = (TOAST_WIDTH - SPACING_SM * 2.0 - TOAST_ICON_SIZE - SPACING_SM)
        .max(INLINE_INPUT_MIN_WIDTH);
    let mut stack_bottom = screen.bottom() - SPACING_MD;

    for toast in snapshots {
        let (icon, icon_tint, bar_fill) = match toast.kind {
            ToastKind::Error => (UiIcon::AlertCircle, p.error_text, p.error_text),
            ToastKind::Success => (UiIcon::CheckCircle, p.syntax_comment, p.text_accent),
        };

        let title_galley = (!toast.title.is_empty()).then(|| {
            let mut job = egui::text::LayoutJob::single_section(
                toast.title,
                egui::TextFormat {
                    font_id: bold_font(FONT_SIZE_UI),
                    color: p.text_bright,
                    ..Default::default()
                },
            );
            job.wrap = TextWrapping {
                max_width: inner_text_width,
                ..Default::default()
            };
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        });

        let desc_galley = (!toast.description.is_empty()).then(|| {
            let mut job = egui::text::LayoutJob::single_section(
                toast.description,
                egui::TextFormat {
                    font_id: FontId::proportional(FONT_SIZE_SMALL),
                    color: p.text_secondary,
                    ..Default::default()
                },
            );
            job.wrap = TextWrapping {
                max_width: inner_text_width,
                ..Default::default()
            };
            ctx.fonts_mut(|fonts| fonts.layout_job(job))
        });

        let title_h = title_galley.as_ref().map_or(0.0, |g| g.size().y);
        let desc_h = desc_galley.as_ref().map_or(0.0, |g| g.size().y);
        let text_gap = if title_galley.is_some() && desc_galley.is_some() {
            SPACING_XXS
        } else {
            0.0
        };
        let text_block_h = title_h + text_gap + desc_h;
        let content_h = text_block_h.max(TOAST_ICON_SIZE);
        let toast_h = SPACING_SM + content_h + SPACING_SM + TOAST_PROGRESS_HEIGHT;

        let eased = 1.0 - (1.0 - toast.slide.clamp(0.0, 1.0)).powi(3);
        let offscreen_x = screen.right() + SPACING_MD;
        let resting_x = screen.right() - TOAST_WIDTH - SPACING_MD;
        let x = offscreen_x + (resting_x - offscreen_x) * eased;
        let y = stack_bottom - toast_h;
        stack_bottom = y - SPACING_SM;

        let toast_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(TOAST_WIDTH, toast_h));
        let hovered = pointer_pos.is_some_and(|pos| toast_rect.contains(pos));
        state.toasts.set_hovered(toast.id, hovered);

        let area_id = egui::Id::unique(("codify_toast", toast.id));
        egui::Area::new(area_id)
            .order(Order::Foreground)
            .fixed_pos(toast_rect.min)
            .constrain(false)
            .fade_in(false)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                Frame::new()
                    .fill(p.bg_menu)
                    .stroke(Stroke::new(STROKE_WIDTH_THIN, p.bg_divider))
                    .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
                    .shadow(menu_shadow())
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(TOAST_WIDTH, toast_h),
                            Sense::hover(),
                        );

                        let body_center_y = rect.top() + SPACING_SM + content_h * 0.5;
                        let icon_center = Pos2::new(
                            rect.left() + SPACING_SM + TOAST_ICON_SIZE * 0.5,
                            body_center_y,
                        );
                        let icon_rect =
                            Rect::from_center_size(icon_center, Vec2::splat(TOAST_ICON_SIZE));
                        ui_icon_image(icon, TOAST_ICON_SIZE, icon_tint).paint_at(ui, icon_rect);

                        let text_x = icon_rect.right() + SPACING_SM;
                        let mut text_y = body_center_y - text_block_h * 0.5;
                        if let Some(galley) = title_galley {
                            ui.painter()
                                .galley(Pos2::new(text_x, text_y), galley, p.text_bright);
                            text_y += title_h + text_gap;
                        }
                        if let Some(galley) = desc_galley {
                            ui.painter()
                                .galley(Pos2::new(text_x, text_y), galley, p.text_secondary);
                        }

                        let bar_top = rect.bottom() - TOAST_PROGRESS_HEIGHT;
                        let track_rect = Rect::from_min_max(
                            Pos2::new(rect.left(), bar_top),
                            Pos2::new(rect.right(), rect.bottom()),
                        );
                        let bar_radius = CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: CORNER_RADIUS_MD,
                            se: CORNER_RADIUS_MD,
                        };
                        ui.painter().rect_filled(track_rect, bar_radius, p.bg_hover);

                        let fill_w = rect.width() * toast.progress;
                        if fill_w > 0.5 {
                            let fill_rect = Rect::from_min_max(
                                Pos2::new(rect.left(), bar_top),
                                Pos2::new(rect.left() + fill_w, rect.bottom()),
                            );
                            let fill_radius = CornerRadius {
                                nw: 0,
                                ne: 0,
                                sw: CORNER_RADIUS_MD,
                                se: if toast.progress >= 0.99 {
                                    CORNER_RADIUS_MD
                                } else {
                                    0
                                },
                            };
                            ui.painter().rect_filled(fill_rect, fill_radius, bar_fill);
                        }
                    });
            });
    }
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::settings::ThemeMode;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::RawInput;

    #[test]
    fn sliding_toast_extends_past_screen_right_without_clamping() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);

        let mut state = WorkspaceState::default();
        state.settings.show_toasts = true;
        state.toasts.push(ToastKind::Success, "Done", "Saved");
        let toast_id = state.toasts.items()[0].id;
        let area_id = egui::Id::unique(("codify_toast", toast_id));
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 512.0));

        let raw = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            show_toasts(ui.ctx(), &mut state);
        });
        out.textures_delta.clear();

        let rendered_rect = ctx
            .memory(|mem| mem.area_rect(area_id))
            .expect("toast area rect should be recorded");
        assert!(rendered_rect.left() >= screen.right());
    }
}
