use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{SPACING_SM, SPACING_XS, TITLEBAR_HEIGHT};
use crate::constants::updater::APP_GITHUB_URL;
use crate::i18n::en::{
    APP_AUTHOR, MENU_FILE, TITLEBAR_CREATED_BY_PREFIX, TOOLTIP_APP_LOGO, TOOLTIP_CLOSE_WINDOW,
    TOOLTIP_MAXIMIZE, TOOLTIP_MINIMIZE, TOOLTIP_RESTORE,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::icons::app::app_logo_image;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::window_corner_radius;
use crate::utils::fade::animate_hover_fade;
use egui::{
    Align, Color32, CornerRadius, Event, Frame, Layout, Margin, Modifiers, PointerButton, Pos2,
    RawInput, Rect, Response, Sense, Stroke, Vec2,
};

pub fn apply_pending_pointer_release(
    raw_input: &mut RawInput,
    pending_release: &mut bool,
    fallback_pos: Pos2,
) {
    if !*pending_release {
        return;
    }
    *pending_release = false;

    let first_primary_event = raw_input.events.iter().find(|event| {
        matches!(
            event,
            Event::PointerButton {
                button: PointerButton::Primary,
                ..
            }
        )
    });
    if matches!(
        first_primary_event,
        Some(Event::PointerButton { pressed: false, .. })
    ) {
        return;
    }

    let pos = raw_input
        .events
        .iter()
        .find_map(|event| match event {
            Event::PointerMoved(p) | Event::PointerButton { pos: p, .. } => Some(*p),
            _ => None,
        })
        .unwrap_or(fallback_pos);

    raw_input.events.insert(
        0,
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    );
}

pub fn show_title_bar(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let top_radius = window_corner_radius(state.is_maximized);
    egui::Panel::top("codify_title_bar")
        .exact_size(TITLEBAR_HEIGHT)
        .frame(
            Frame::new()
                .fill(palette().bg_titlebar)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius {
                    nw: top_radius,
                    ne: top_radius,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(Margin::ZERO),
        )
        .show(ui, |ui| {
            let full_rect = ui.max_rect();
            let modal_blocked = state.modal.is_open();
            let menu_open = state.menus.is_any_open();
            let mut file_btn_rect = Rect::NOTHING;
            let logo_slot_left = full_rect.right() - TITLEBAR_HEIGHT - SPACING_SM * 2.0;

            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(full_rect)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(SPACING_SM);
                    if !modal_blocked {
                        draw_traffic_lights(ui, state.is_maximized, false, actions);
                    } else {
                        let mut ignored = Vec::new();
                        draw_traffic_lights(ui, state.is_maximized, true, &mut ignored);
                    }
                    ui.add_space(SPACING_SM);

                    let file_btn = draw_file_menu_button(
                        ui,
                        state.menus.file_menu_open,
                        modal_blocked,
                    );
                    file_btn_rect = file_btn.rect;
                    state.menus.file_menu_button_rect = Some(file_btn.rect);
                    if !modal_blocked && file_btn.clicked() {
                        let anchor = Pos2::new(
                            file_btn.rect.left(),
                            file_btn.rect.bottom() + SPACING_XS,
                        );
                        state.menus.toggle_file_menu(anchor);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(SPACING_SM);
                        let logo_sense = if modal_blocked {
                            Sense::empty()
                        } else {
                            Sense::click()
                        };
                        let (logo_rect, logo_response) =
                            ui.allocate_exact_size(Vec2::splat(TITLEBAR_HEIGHT), logo_sense);
                        let logo_highlight = animate_hover_fade(
                            ui.ctx(),
                            ui.make_persistent_id("codify_logo_btn_hover"),
                            !modal_blocked && logo_response.hovered(),
                        );
                        if logo_highlight > 0.0 {
                            ui.painter().rect_filled(
                                logo_rect,
                                CornerRadius::ZERO,
                                palette().bg_hover.gamma_multiply(logo_highlight),
                            );
                        }
                        let logo_response = if modal_blocked {
                            logo_response
                        } else {
                            logo_response
                                .on_hover_text(TOOLTIP_APP_LOGO)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                        };
                        app_logo_image(TITLEBAR_HEIGHT).paint_at(ui, logo_rect);
                        if !modal_blocked && logo_response.clicked() {
                            actions.push(UiAction::OpenExternalUrl(APP_GITHUB_URL.to_owned()));
                        }
                    });
                },
            );

            let title_text = format!("{TITLEBAR_CREATED_BY_PREFIX} {APP_AUTHOR}");
            let title_galley = ui.painter().layout_no_wrap(
                title_text,
                egui::FontId::proportional(FONT_SIZE_UI),
                palette().text_secondary,
            );
            let title_left = full_rect.center().x - title_galley.size().x * 0.5;
            let title_right = title_left + title_galley.size().x;
            let left_bound = file_btn_rect.right() + SPACING_SM;
            let right_bound = logo_slot_left - SPACING_SM;
            if title_left >= left_bound && title_right <= right_bound {
                let title_pos = Pos2::new(
                    title_left,
                    full_rect.center().y - title_galley.size().y * 0.5,
                );
                ui.painter()
                    .galley(title_pos, title_galley, palette().text_secondary);
            }

            let drag_rect = Rect::from_min_max(
                Pos2::new(file_btn_rect.right(), full_rect.top()),
                Pos2::new(
                    logo_slot_left.max(file_btn_rect.right()),
                    full_rect.bottom(),
                ),
            );
            if !modal_blocked && !menu_open && drag_rect.width() > 0.0 {
                let drag_response = ui.interact(
                    drag_rect,
                    ui.scope_id().with("titlebar_drag_area"),
                    Sense::click_and_drag(),
                );
                if drag_response.double_clicked() {
                    actions.push(UiAction::ToggleMaximize);
                } else if drag_response.drag_started() {
                    actions.push(UiAction::StartWindowDrag);
                }
            }
        });
}

fn draw_file_menu_button(ui: &mut egui::Ui, is_open: bool, blocked: bool) -> Response {
    let text_galley = ui.painter().layout_no_wrap(
        MENU_FILE.to_owned(),
        egui::FontId::proportional(FONT_SIZE_UI),
        palette().text_primary,
    );
    let desired = Vec2::new(
        text_galley.size().x + SPACING_SM * 2.0,
        TITLEBAR_HEIGHT,
    );
    let sense = if blocked {
        Sense::empty()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);
    let highlight = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id("codify_file_btn_hover"),
        !blocked && (is_open || response.hovered()),
    );
    if highlight > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::ZERO,
            palette().bg_hover.gamma_multiply(highlight),
        );
    }
    let text_pos = Pos2::new(
        rect.left() + SPACING_SM,
        rect.center().y - text_galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, text_galley, palette().text_primary);
    response
}

fn draw_traffic_lights(
    ui: &mut egui::Ui,
    is_maximized: bool,
    blocked: bool,
    actions: &mut Vec<UiAction>,
) {
    let p = palette();
    if draw_traffic_light(
        ui,
        p.window_btn_close,
        p.window_btn_close_hover,
        TOOLTIP_CLOSE_WINDOW,
        "win_close",
        blocked,
    )
    .clicked()
    {
        actions.push(UiAction::CloseWindow);
    }

    ui.add_space(SPACING_XS);

    if draw_traffic_light(
        ui,
        p.window_btn_minimize,
        p.window_btn_minimize_hover,
        TOOLTIP_MINIMIZE,
        "win_min",
        blocked,
    )
    .clicked()
    {
        actions.push(UiAction::MinimizeWindow);
    }

    ui.add_space(SPACING_XS);

    let max_tip = if is_maximized {
        TOOLTIP_RESTORE
    } else {
        TOOLTIP_MAXIMIZE
    };
    if draw_traffic_light(
        ui,
        p.window_btn_maximize,
        p.window_btn_maximize_hover,
        max_tip,
        "win_max",
        blocked,
    )
    .clicked()
    {
        actions.push(UiAction::ToggleMaximize);
    }
}

fn draw_traffic_light(
    ui: &mut egui::Ui,
    base_color: Color32,
    hover_color: Color32,
    tooltip: &str,
    id_salt: &str,
    blocked: bool,
) -> Response {
    let sense = if blocked {
        Sense::empty()
    } else {
        Sense::click()
    };
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ICON_SIZE_UI, TITLEBAR_HEIGHT), sense);
    let response = if blocked {
        response
    } else {
        response.on_hover_text(tooltip)
    };
    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(("win_btn_hover", id_salt)),
        !blocked && response.hovered(),
    );
    let tint = base_color.lerp_to_gamma(hover_color, hover_fade);
    let dot_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE_UI));
    ui_icon_image(UiIcon::WindowDot, ICON_SIZE_UI, tint).paint_at(ui, dot_rect);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::layout::{WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH};
    use crate::ui::icons::register_image_loaders;
    use crate::ui::theme::style::{apply_theme, configure_fonts};

    #[test]
    fn repeated_titlebar_drag_succeeds_even_when_compositor_consumes_release() {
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
        let drag_start = Pos2::new(size.x * 0.5, TITLEBAR_HEIGHT * 0.5);
        let drag_move = Pos2::new(drag_start.x + 32.0, drag_start.y);
        let mut time = 0.0;

        let mut run_frame = |state: &mut WorkspaceState, mut events: Vec<Event>| -> Vec<UiAction> {
            time += 1.0 / 64.0;
            let mut raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(time),
                events: std::mem::take(&mut events),
                ..Default::default()
            };
            apply_pending_pointer_release(&mut raw, &mut state.pending_pointer_release, drag_start);
            let mut emitted = Vec::new();
            let mut out = ctx.run_ui(raw, |ui| {
                show_title_bar(ui, state, &mut emitted);
            });
            out.textures_delta.clear();
            if emitted
                .iter()
                .any(|action| matches!(action, UiAction::StartWindowDrag))
            {
                ctx.stop_dragging();
                state.pending_pointer_release = true;
            }
            emitted
        };

        run_frame(&mut state, vec![]);
        run_frame(&mut state, vec![Event::PointerMoved(drag_start)]);
        run_frame(
            &mut state,
            vec![Event::PointerButton {
                pos: drag_start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        let first_drag = run_frame(&mut state, vec![Event::PointerMoved(drag_move)]);
        assert!(
            first_drag
                .iter()
                .any(|action| matches!(action, UiAction::StartWindowDrag))
        );

        run_frame(&mut state, vec![]);
        run_frame(&mut state, vec![Event::PointerMoved(drag_start)]);
        run_frame(
            &mut state,
            vec![Event::PointerButton {
                pos: drag_start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        let second_drag = run_frame(&mut state, vec![Event::PointerMoved(drag_move)]);
        assert!(
            second_drag
                .iter()
                .any(|action| matches!(action, UiAction::StartWindowDrag))
        );
    }

    #[test]
    fn titlebar_centers_app_author_label_and_rounds_top_corners() {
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
        let mut actions = Vec::new();
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(1.0 / 64.0),
                ..Default::default()
            },
            |ui| {
                show_title_bar(ui, &mut state, &mut actions);
            },
        );
        out.textures_delta.clear();

        let expected_label = format!("{TITLEBAR_CREATED_BY_PREFIX} {APP_AUTHOR}");
        let expected_radius = window_corner_radius(false);
        let mut found_title_center = None;
        let mut found_top_radius = None;

        for clipped in &out.shapes {
            match &clipped.shape {
                egui::Shape::Text(text) if text.galley.job.text == expected_label => {
                    found_title_center = Some(text.pos.x + text.galley.size().x * 0.5);
                }
                egui::Shape::Rect(rect)
                    if rect.rect.width() >= size.x - 1.0
                        && (rect.rect.height() - TITLEBAR_HEIGHT).abs() <= 1.0 =>
                {
                    found_top_radius = Some(rect.corner_radius);
                }
                _ => {}
            }
        }

        let center = found_title_center.expect("expected centered titlebar text");
        assert!(
            (center - size.x * 0.5).abs() <= 1.0,
            "title text not centered: {center} vs {}",
            size.x * 0.5
        );
        let radius = found_top_radius.expect("expected titlebar background rect");
        assert_eq!(
            radius,
            CornerRadius {
                nw: expected_radius,
                ne: expected_radius,
                sw: 0,
                se: 0,
            }
        );

        state.is_maximized = true;
        let mut max_out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(2.0 / 64.0),
                ..Default::default()
            },
            |ui| {
                show_title_bar(ui, &mut state, &mut actions);
            },
        );
        max_out.textures_delta.clear();
        let max_radius = max_out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect)
                if rect.rect.width() >= size.x - 1.0
                    && (rect.rect.height() - TITLEBAR_HEIGHT).abs() <= 1.0 =>
            {
                Some(rect.corner_radius)
            }
            _ => None,
        });
        assert_eq!(max_radius, Some(CornerRadius::ZERO));
    }

    #[test]
    fn clicking_titlebar_logo_opens_github_unless_modal_is_open() {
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
        let logo_pos = Pos2::new(
            size.x - SPACING_SM - TITLEBAR_HEIGHT * 0.5,
            TITLEBAR_HEIGHT * 0.5,
        );
        let mut time = 0.0;

        let mut click_logo = |state: &mut WorkspaceState| -> Vec<UiAction> {
            let mut last = Vec::new();
            for events in [
                vec![Event::PointerMoved(logo_pos)],
                vec![Event::PointerButton {
                    pos: logo_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                }],
                vec![Event::PointerButton {
                    pos: logo_pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
            ] {
                time += 1.0 / 64.0;
                let mut emitted = Vec::new();
                let mut out = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        show_title_bar(ui, state, &mut emitted);
                    },
                );
                out.textures_delta.clear();
                last = emitted;
            }
            last
        };

        let emitted = click_logo(&mut state);
        assert!(emitted.iter().any(|action| {
            matches!(action, UiAction::OpenExternalUrl(url) if url == APP_GITHUB_URL)
        }));

        state.modal = crate::state::modal::ActiveModal::Settings {
            category: crate::models::settings::SettingsCategory::General,
        };
        let blocked_emitted = click_logo(&mut state);
        assert!(blocked_emitted.is_empty());
    }
}
