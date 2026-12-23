use crate::constants::animation::FADE_DURATION_SEC;
use crate::constants::editor::{FONT_SIZE_SMALL, FONT_SIZE_TITLE};
use crate::constants::icons::ICON_SIZE_SPINNER;
use crate::constants::layout::{
    CORNER_RADIUS_SM, SPACING_LG, SPACING_SM, SPLASH_PROGRESS_HEIGHT, SPLASH_PROGRESS_WIDTH,
};
use crate::i18n::app_display_name;
use crate::i18n::en::{
    LOADING_LABEL, UPDATE_STATUS_CHECKING, UPDATE_STATUS_DOWNLOADING_PREFIX,
    UPDATE_STATUS_INSTALLING, UPDATE_STATUS_RESTARTING_PREFIX,
};
use crate::models::updater::{UpdatePhase, UpdateStatus};
use crate::state::startup::StartupState;
use crate::ui::icons::app::app_logo_image;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{bold_font, window_corner_radius};
use crate::utils::bytes::format_byte_pair;
use egui::{Align, CornerRadius, FontId, Frame, Label, Layout, Pos2, Rect, RichText, Stroke, Vec2};

const INDETERMINATE_BAR_RATIO: f32 = 0.25;
const INDETERMINATE_SPEED: f64 = 1.0;

pub fn show_splash_overlay(
    ctx: &egui::Context,
    startup: &StartupState,
    status: &UpdateStatus,
    is_maximized: bool,
    opacity: f32,
) {
    if opacity <= 0.0 {
        return;
    }

    let screen = ctx.content_rect();
    let p = palette();
    let status_text = format_splash_status(startup, status);
    let progress = splash_progress_target(startup, status);

    egui::Area::new(egui::Id::unique("codify_splash_overlay"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .constrain(false)
        .fade_in(false)
        .interactable(opacity > 0.5)
        .show(ctx, |ui| {
            ui.set_opacity(opacity.clamp(0.0, 1.0));
            Frame::new()
                .fill(p.bg_app)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(window_corner_radius(is_maximized)))
                .show(ui, |ui| {
                    ui.set_min_size(screen.size());
                    ui.with_layout(Layout::top_down(Align::Center), |ui| {
                        let content_height = ICON_SIZE_SPINNER
                            + SPACING_LG
                            + SPLASH_PROGRESS_HEIGHT
                            + SPACING_SM
                            + FONT_SIZE_SMALL;
                        let vertical_pad =
                            ((screen.height() - content_height) * 0.5).max(SPACING_LG);
                        ui.add_space(vertical_pad);

                        ui.horizontal(|ui| {
                            let app_name = app_display_name();
                            let galley = ui.painter().layout_no_wrap(
                                app_name.clone(),
                                bold_font(FONT_SIZE_TITLE),
                                p.text_bright,
                            );
                            let row_width = ICON_SIZE_SPINNER + SPACING_SM + galley.size().x;
                            let left_pad = ((ui.available_width() - row_width) * 0.5).max(0.0);
                            ui.add_space(left_pad);
                            ui.add(app_logo_image(ICON_SIZE_SPINNER));
                            ui.add_space(SPACING_SM);
                            ui.add(
                                Label::new(
                                    RichText::new(app_name)
                                        .font(bold_font(FONT_SIZE_TITLE))
                                        .color(p.text_bright),
                                )
                                .selectable(false),
                            );
                        });

                        ui.add_space(SPACING_LG);
                        draw_progress_bar(ui, progress);

                        ui.add_space(SPACING_SM);
                        ui.add(
                            Label::new(
                                RichText::new(status_text)
                                    .font(FontId::proportional(FONT_SIZE_SMALL))
                                    .color(p.text_secondary),
                            )
                            .selectable(false),
                        );
                    });
                });
        });
}

fn splash_progress_target(startup: &StartupState, status: &UpdateStatus) -> Option<f32> {
    match status.phase {
        UpdatePhase::Downloading => {
            if status.bytes_total > 0 {
                Some((status.bytes_downloaded as f32 / status.bytes_total as f32).clamp(0.0, 1.0))
            } else if status.percent > 0 {
                Some((status.percent as f32 / 100.0).clamp(0.0, 1.0))
            } else {
                None
            }
        }
        UpdatePhase::ReadyToRestart => Some(1.0),
        UpdatePhase::Installing | UpdatePhase::Checking => None,
        UpdatePhase::Idle | UpdatePhase::UpToDate | UpdatePhase::Failed => {
            if startup.is_loading() && !startup.is_update_check_pending() {
                Some(startup.progress_ratio())
            } else {
                None
            }
        }
    }
}

fn format_splash_status(startup: &StartupState, status: &UpdateStatus) -> String {
    match status.phase {
        UpdatePhase::Downloading => {
            if status.bytes_total > 0 {
                format!(
                    "{UPDATE_STATUS_DOWNLOADING_PREFIX} {}",
                    format_byte_pair(status.bytes_downloaded, status.bytes_total)
                )
            } else if status.percent > 0 {
                format!("{UPDATE_STATUS_DOWNLOADING_PREFIX} {}%...", status.percent)
            } else {
                format!("{UPDATE_STATUS_DOWNLOADING_PREFIX}...")
            }
        }
        UpdatePhase::Installing => UPDATE_STATUS_INSTALLING.to_owned(),
        UpdatePhase::ReadyToRestart => format!(
            "{UPDATE_STATUS_RESTARTING_PREFIX} {}...",
            status.version.as_deref().unwrap_or_default()
        ),
        UpdatePhase::Checking => UPDATE_STATUS_CHECKING.to_owned(),
        UpdatePhase::Idle | UpdatePhase::UpToDate | UpdatePhase::Failed => {
            if startup.is_loading() && startup.is_update_check_pending() {
                UPDATE_STATUS_CHECKING.to_owned()
            } else {
                LOADING_LABEL.to_owned()
            }
        }
    }
}

fn draw_progress_bar(ui: &mut egui::Ui, target_progress: Option<f32>) {
    let p = palette();
    let (track_rect, _) = ui.allocate_exact_size(
        Vec2::new(SPLASH_PROGRESS_WIDTH, SPLASH_PROGRESS_HEIGHT),
        egui::Sense::hover(),
    );
    let radius = CornerRadius::same(CORNER_RADIUS_SM);
    let painter = ui.painter().with_clip_rect(track_rect);
    painter.rect_filled(track_rect, radius, p.bg_hover);

    let fill_rect = match target_progress {
        Some(target) => {
            let smooth = ui.ctx().animate_value_with_time(
                egui::Id::unique("codify_splash_progress"),
                target,
                FADE_DURATION_SEC,
            );
            Rect::from_min_size(
                track_rect.min,
                Vec2::new(track_rect.width() * smooth.clamp(0.0, 1.0), track_rect.height()),
            )
        }
        None => {
            let segment_w = track_rect.width() * INDETERMINATE_BAR_RATIO;
            let travel = track_rect.width() + segment_w;
            let t = ui.ctx().input(|i| i.time) * INDETERMINATE_SPEED;
            let offset = ((t.fract() as f32) * travel) - segment_w;
            Rect::from_min_size(
                Pos2::new(track_rect.left() + offset, track_rect.top()),
                Vec2::new(segment_w, track_rect.height()),
            )
            .intersect(track_rect)
        }
    };

    if fill_rect.width() > 0.5 {
        painter.rect_filled(fill_rect, radius, p.text_accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_downloading_progress_with_byte_pair() {
        let startup = StartupState::new(false);
        let status = UpdateStatus {
            phase: UpdatePhase::Downloading,
            bytes_downloaded: 4 * 1024 * 1024,
            bytes_total: 16 * 1024 * 1024,
            percent: 25,
            ..UpdateStatus::default()
        };
        assert_eq!(
            format_splash_status(&startup, &status),
            "Downloading update 4.00 / 16.00 MB"
        );
        assert_eq!(splash_progress_target(&startup, &status), Some(0.25));
    }

    #[test]
    fn formats_installing_and_restarting_states() {
        let startup = StartupState::new(false);
        let installing = UpdateStatus {
            phase: UpdatePhase::Installing,
            ..UpdateStatus::default()
        };
        assert_eq!(
            format_splash_status(&startup, &installing),
            UPDATE_STATUS_INSTALLING
        );
        assert_eq!(splash_progress_target(&startup, &installing), None);

        let restarting = UpdateStatus {
            phase: UpdatePhase::ReadyToRestart,
            version: Some("0.2.0".to_owned()),
            ..UpdateStatus::default()
        };
        assert_eq!(
            format_splash_status(&startup, &restarting),
            "Restarting to apply version 0.2.0..."
        );
        assert_eq!(splash_progress_target(&startup, &restarting), Some(1.0));
    }

    #[test]
    fn formats_startup_loading_and_update_checking_states() {
        let mut startup = StartupState::new(true);
        startup.mark_settings_loaded();
        let checking = UpdateStatus {
            phase: UpdatePhase::Checking,
            ..UpdateStatus::default()
        };
        assert_eq!(
            format_splash_status(&startup, &checking),
            UPDATE_STATUS_CHECKING
        );
        assert_eq!(splash_progress_target(&startup, &checking), None);

        let mut local_startup = StartupState::new(false);
        local_startup.mark_settings_loaded();
        let idle = UpdateStatus::default();
        assert_eq!(format_splash_status(&local_startup, &idle), LOADING_LABEL);
        assert_eq!(
            splash_progress_target(&local_startup, &idle),
            Some(1.0 / 3.0)
        );
    }
}
