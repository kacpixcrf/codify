use std::time::Instant;

use crate::constants::agent::{
    AGENT_CONTROL_HEIGHT, AGENT_CUSTOM_PROMPT_HEIGHT, AGENT_INPUT_MIN_WIDTH, AGENT_MAX_TOKENS_MAX,
    AGENT_MAX_TOKENS_MIN, AGENT_MODEL_AUTO_ID, AGENT_TEMPERATURE_DECIMALS, AGENT_TEMPERATURE_MAX,
    AGENT_TEMPERATURE_MIN, AGENT_TEMPERATURE_STEP, TYPING_CPM_MAX, TYPING_CPM_MIN, TYPING_CPM_STEP,
};
use crate::constants::editor::{FONT_SIZE_SMALL, FONT_SIZE_UI};
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{CORNER_RADIUS_SM, SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN};
use crate::i18n::en::{
    AGENT_API_KEY_LABEL, AGENT_API_KEY_PLACEHOLDER, AGENT_ASCII_ONLY_LABEL, AGENT_BASE_URL_LABEL,
    AGENT_BASE_URL_PLACEHOLDER, AGENT_CANCEL_GENERATION_BUTTON, AGENT_CLEAR_TYPING_BUTTON,
    AGENT_CLEAR_UNAVAILABLE_BUTTON, AGENT_COMPATIBILITY_DESC, AGENT_COMPATIBILITY_TITLE,
    AGENT_CUSTOM_PROMPT_ENABLED_LABEL, AGENT_CUSTOM_PROMPT_PLACEHOLDER, AGENT_FALLBACK_LABEL,
    AGENT_GENERATING_SHORT_LABEL, AGENT_HINT_PREFIX, AGENT_MAX_TOKENS_LABEL,
    AGENT_MODEL_AUTO_LABEL, AGENT_MODEL_LABEL, AGENT_MODEL_UNAVAILABLE_TAG,
    AGENT_PAUSE_TYPING_BUTTON, AGENT_RESUME_TYPING_BUTTON, AGENT_RUN_BUTTON,
    AGENT_SHOW_TOASTS_LABEL, AGENT_TEMPERATURE_LABEL, AGENT_TEST_MODELS_BUTTON,
    AGENT_TESTING_LABEL, AGENT_TOOLTIP_HIDE_KEY, AGENT_TOOLTIP_SHOW_KEY, AGENT_TYPING_ARROWS_LABEL,
    AGENT_TYPING_ENABLED_LABEL, AGENT_TYPING_SPEED_LABEL, AGENT_TYPING_TYPOS_LABEL,
    SHORTCUT_AGENT_CLEAR, SHORTCUT_AGENT_SOLVE, SIDEBAR_AGENT_TITLE,
};
use crate::models::agent::{
    AgentModelMode, AgentStatusKind, current_unix_sec, normalize_base_url_key,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::icons::ui::{UiIcon, paint_spinner, ui_icon_image};
use crate::ui::layout::sidebar_header::show_sidebar_header;
use crate::ui::layout::sidebar_panel::show_sliding_sidebar_panel;
use crate::ui::menus::popup_menu::configure_menu_scroll;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{show_borderless_slider, show_editor_scroll_area};
use crate::utils::fade::animate_hover_fade;
use egui::{
    Align2, ComboBox, CornerRadius, FontId, Frame, Label, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Slider, Stroke, TextEdit, Vec2,
};

pub fn show_agent_sidebar(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    visual_width: f32,
    actions: &mut Vec<UiAction>,
) -> Rect {
    show_sliding_sidebar_panel(
        ui,
        "codify_agent_sidebar",
        state.sidebar_width,
        visual_width,
        |ui| {
            show_sidebar_header(ui, SIDEBAR_AGENT_TITLE, None);
            configure_menu_scroll(ui);

            show_editor_scroll_area(
                ui,
                ScrollArea::vertical()
                    .id_salt("codify_agent_scroll")
                    .auto_shrink([false, false]),
                |ui| {
                    Frame::new()
                        .inner_margin(Margin::same(SPACING_SM as i8))
                        .show(ui, |ui| {
                            let content_w = ui.available_width().max(AGENT_INPUT_MIN_WIDTH);
                            ui.set_width(content_w);
                            ui.spacing_mut().item_spacing.y = SPACING_SM;

                            show_compatibility_banner(ui);

                            let mut config_changed = false;
                            config_changed |= show_endpoint_fields(ui, state);

                            let test_label = if state.agent.is_testing {
                                AGENT_TESTING_LABEL
                            } else {
                                AGENT_TEST_MODELS_BUTTON
                            };
                            if draw_agent_button(
                                ui,
                                "agent_test_models_btn",
                                test_label,
                                state.agent.is_testing,
                                !state.agent.is_testing && !state.agent.is_running,
                                false,
                            ) {
                                actions.push(UiAction::AgentTestModels);
                            }

                            config_changed |= show_model_controls(ui, state, actions);

                            if config_changed {
                                state.mark_agent_config_dirty();
                            }

                            if state.agent.is_typing() {
                                let is_paused = state.agent.is_typing_paused();
                                let pause_label = if is_paused {
                                    AGENT_RESUME_TYPING_BUTTON
                                } else {
                                    AGENT_PAUSE_TYPING_BUTTON
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACING_XS;
                                    let btn_w = ((ui.available_width() - SPACING_XS) * 0.5)
                                        .max(AGENT_INPUT_MIN_WIDTH);
                                    if draw_agent_button_with_width(
                                        ui,
                                        "agent_pause_typing_btn",
                                        pause_label,
                                        btn_w,
                                        !is_paused,
                                        true,
                                        is_paused,
                                    ) {
                                        actions.push(UiAction::AgentTogglePauseTyping);
                                    }
                                    if draw_agent_button_with_width(
                                        ui,
                                        "agent_clear_typing_btn",
                                        AGENT_CLEAR_TYPING_BUTTON,
                                        btn_w,
                                        false,
                                        true,
                                        false,
                                    ) {
                                        actions.push(UiAction::AgentCancel);
                                    }
                                });
                            } else if state.agent.is_running {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACING_XS;
                                    let btn_w = ((ui.available_width() - SPACING_XS) * 0.5)
                                        .max(AGENT_INPUT_MIN_WIDTH);
                                    let _ = draw_agent_button_with_width(
                                        ui,
                                        "agent_generating_btn",
                                        AGENT_GENERATING_SHORT_LABEL,
                                        btn_w,
                                        true,
                                        false,
                                        true,
                                    );
                                    if draw_agent_button_with_width(
                                        ui,
                                        "agent_cancel_generation_btn",
                                        AGENT_CANCEL_GENERATION_BUTTON,
                                        btn_w,
                                        false,
                                        true,
                                        false,
                                    ) {
                                        actions.push(UiAction::AgentCancel);
                                    }
                                });
                            } else if draw_agent_button(
                                ui,
                                "agent_run_btn",
                                AGENT_RUN_BUTTON,
                                false,
                                true,
                                true,
                            ) {
                                actions.push(UiAction::AgentSolveCursorQuestion);
                            }

                            ui.add(
                                Label::new(
                                    RichText::new(format!(
                                        "{AGENT_HINT_PREFIX} {SHORTCUT_AGENT_SOLVE} ({SHORTCUT_AGENT_CLEAR} to clear)."
                                    ))
                                    .font(FontId::proportional(FONT_SIZE_SMALL))
                                    .color(palette().text_secondary),
                                )
                                .wrap(),
                            );

                            show_status_line(ui, state);
                        });
                },
            );
        },
    )
}

fn show_compatibility_banner(ui: &mut egui::Ui) {
    let p = palette();
    Frame::new()
        .fill(p.bg_input)
        .stroke(Stroke::new(STROKE_WIDTH_THIN, p.bg_divider))
        .corner_radius(CornerRadius::same(CORNER_RADIUS_SM))
        .inner_margin(Margin::same(SPACING_SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = SPACING_XS;
            ui.add(
                Label::new(
                    RichText::new(AGENT_COMPATIBILITY_TITLE)
                        .strong()
                        .font(FontId::proportional(FONT_SIZE_UI))
                        .color(p.text_bright),
                )
                .selectable(false)
                .wrap(),
            );
            ui.add(
                Label::new(
                    RichText::new(AGENT_COMPATIBILITY_DESC)
                        .font(FontId::proportional(FONT_SIZE_SMALL))
                        .color(p.text_secondary),
                )
                .selectable(false)
                .wrap(),
            );
        });
}

fn show_endpoint_fields(ui: &mut egui::Ui, state: &mut WorkspaceState) -> bool {
    let mut changed = false;
    let p = palette();

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = SPACING_XS;
        ui.add(
            Label::new(
                RichText::new(AGENT_BASE_URL_LABEL)
                    .font(FontId::proportional(FONT_SIZE_SMALL))
                    .color(p.text_secondary),
            )
            .selectable(false),
        );
        let url_resp = ui.add(
            TextEdit::singleline(&mut state.agent.config.base_url)
                .hint_text(AGENT_BASE_URL_PLACEHOLDER)
                .align(Align2::LEFT_CENTER)
                .desired_width(ui.available_width())
                .min_size(Vec2::new(AGENT_INPUT_MIN_WIDTH, AGENT_CONTROL_HEIGHT)),
        );
        if url_resp.changed() {
            changed = true;
        }
    });

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = SPACING_XS;
        ui.add(
            Label::new(
                RichText::new(AGENT_API_KEY_LABEL)
                    .font(FontId::proportional(FONT_SIZE_SMALL))
                    .color(p.text_secondary),
            )
            .selectable(false),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACING_XS;
            let input_w = (ui.available_width() - AGENT_CONTROL_HEIGHT - SPACING_XS)
                .max(AGENT_INPUT_MIN_WIDTH);
            let key_resp = ui.add(
                TextEdit::singleline(&mut state.agent.config.api_key)
                    .password(!state.agent.show_api_key)
                    .hint_text(AGENT_API_KEY_PLACEHOLDER)
                    .align(Align2::LEFT_CENTER)
                    .desired_width(input_w)
                    .min_size(Vec2::new(AGENT_INPUT_MIN_WIDTH, AGENT_CONTROL_HEIGHT)),
            );
            if key_resp.changed() {
                changed = true;
            }

            let (icon, tooltip) = if state.agent.show_api_key {
                (UiIcon::EyeOff, AGENT_TOOLTIP_HIDE_KEY)
            } else {
                (UiIcon::Eye, AGENT_TOOLTIP_SHOW_KEY)
            };
            let (btn_rect, btn_resp) =
                ui.allocate_exact_size(Vec2::splat(AGENT_CONTROL_HEIGHT), Sense::click());
            let btn_resp = btn_resp.on_hover_text(tooltip);
            let hover_fade = animate_hover_fade(
                ui.ctx(),
                ui.make_persistent_id("agent_toggle_key_visibility"),
                btn_resp.hovered(),
            );
            let bg = p
                .bg_button_secondary
                .lerp_to_gamma(p.bg_button_secondary_hover, hover_fade);
            ui.painter()
                .rect_filled(btn_rect, CornerRadius::same(CORNER_RADIUS_SM), bg);
            let icon_rect = Rect::from_center_size(btn_rect.center(), Vec2::splat(ICON_SIZE_UI));
            ui_icon_image(icon, ICON_SIZE_UI, p.text_primary).paint_at(ui, icon_rect);
            if btn_resp.clicked() {
                state.agent.show_api_key = !state.agent.show_api_key;
            }
        });
    });

    changed
}

fn show_model_controls(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) -> bool {
    let mut changed = false;
    let p = palette();
    let now_unix = current_unix_sec();
    let base_url_key = normalize_base_url_key(&state.agent.config.base_url);
    let unavailable_count = state
        .agent
        .config
        .unavailable_count_for(&base_url_key, now_unix);

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = SPACING_XS;
        ui.add(
            Label::new(
                RichText::new(AGENT_MODEL_LABEL)
                    .font(FontId::proportional(FONT_SIZE_SMALL))
                    .color(p.text_secondary),
            )
            .selectable(false),
        );

        let selected_label = match state.agent.config.model_mode {
            AgentModelMode::Auto => AGENT_MODEL_AUTO_LABEL.to_owned(),
            AgentModelMode::Pinned => {
                if state.agent.config.pinned_model.is_empty() {
                    AGENT_MODEL_AUTO_LABEL.to_owned()
                } else {
                    let display = state
                        .agent
                        .config
                        .model_display_name(&state.agent.config.pinned_model)
                        .to_owned();
                    if state.agent.config.is_model_unavailable_cached(
                        &base_url_key,
                        &state.agent.config.pinned_model,
                        now_unix,
                    ) {
                        format!("{display} ({AGENT_MODEL_UNAVAILABLE_TAG})")
                    } else {
                        display
                    }
                }
            }
        };

        ComboBox::from_id_salt("codify_agent_model_select")
            .width(ui.available_width())
            .selected_text(selected_label)
            .show_ui(ui, |ui| {
                let is_auto = state.agent.config.model_mode == AgentModelMode::Auto;
                if ui.selectable_label(is_auto, AGENT_MODEL_AUTO_LABEL).clicked() {
                    state.agent.config.model_mode = AgentModelMode::Auto;
                    changed = true;
                }
                let models = state.agent.config.available_models.clone();
                for model in models {
                    if model.id == AGENT_MODEL_AUTO_ID
                        || state.agent.config.is_model_unavailable_cached(
                            &base_url_key,
                            &model.id,
                            now_unix,
                        )
                    {
                        continue;
                    }
                    let is_selected = state.agent.config.model_mode == AgentModelMode::Pinned
                        && state.agent.config.pinned_model == model.id;
                    if ui.selectable_label(is_selected, model.label()).clicked() {
                        state.agent.config.model_mode = AgentModelMode::Pinned;
                        state.agent.config.pinned_model = model.id;
                        changed = true;
                    }
                }
            });
    });

    if unavailable_count > 0
        && draw_agent_button(
            ui,
            "agent_clear_unavailable_cache_btn",
            &format!("{AGENT_CLEAR_UNAVAILABLE_BUTTON} ({unavailable_count})"),
            false,
            !state.agent.is_running,
            false,
        )
    {
        actions.push(UiAction::AgentClearUnavailableCache);
    }

    if ui
        .checkbox(
            &mut state.agent.config.fallback_on_rate_limit,
            AGENT_FALLBACK_LABEL,
        )
        .changed()
    {
        changed = true;
    }

    if ui
        .checkbox(&mut state.agent.config.ascii_only, AGENT_ASCII_ONLY_LABEL)
        .changed()
    {
        changed = true;
    }

    if ui
        .checkbox(
            &mut state.agent.config.custom_prompt_enabled,
            AGENT_CUSTOM_PROMPT_ENABLED_LABEL,
        )
        .changed()
    {
        changed = true;
    }

    if state.agent.config.custom_prompt_enabled {
        let prompt_resp = ui.add(
            TextEdit::multiline(&mut state.agent.config.custom_prompt)
                .id_salt("codify_agent_custom_prompt")
                .hint_text(AGENT_CUSTOM_PROMPT_PLACEHOLDER)
                .desired_width(ui.available_width())
                .min_size(Vec2::new(AGENT_INPUT_MIN_WIDTH, AGENT_CUSTOM_PROMPT_HEIGHT)),
        );
        if prompt_resp.changed() {
            changed = true;
        }
    }

    if ui
        .checkbox(&mut state.agent.config.show_toasts, AGENT_SHOW_TOASTS_LABEL)
        .changed()
    {
        changed = true;
    }

    if ui
        .checkbox(
            &mut state.agent.config.typing.enabled,
            AGENT_TYPING_ENABLED_LABEL,
        )
        .changed()
    {
        changed = true;
    }

    let typing_enabled = state.agent.config.typing.enabled;
    ui.add_enabled_ui(typing_enabled, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = SPACING_XS;
            ui.add(
                Label::new(
                    RichText::new(AGENT_TYPING_SPEED_LABEL)
                        .font(FontId::proportional(FONT_SIZE_SMALL))
                        .color(p.text_secondary),
                )
                .selectable(false),
            );
            let cpm_resp = show_borderless_slider(ui, |ui| {
                ui.add(
                    Slider::new(
                        &mut state.agent.config.typing.speed_cpm,
                        TYPING_CPM_MIN..=TYPING_CPM_MAX,
                    )
                    .step_by(TYPING_CPM_STEP as f64),
                )
            });
            if cpm_resp.changed() {
                changed = true;
                if state.agent.sync_typing_speed(Instant::now()) {
                    ui.ctx().request_repaint();
                }
            }
        });

        if ui
            .checkbox(
                &mut state.agent.config.typing.allow_typos,
                AGENT_TYPING_TYPOS_LABEL,
            )
            .changed()
        {
            changed = true;
        }

        if ui
            .checkbox(
                &mut state.agent.config.typing.arrow_corrections,
                AGENT_TYPING_ARROWS_LABEL,
            )
            .changed()
        {
            changed = true;
        }
    });

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = SPACING_XS;
        ui.add(
            Label::new(
                RichText::new(AGENT_TEMPERATURE_LABEL)
                    .font(FontId::proportional(FONT_SIZE_SMALL))
                    .color(p.text_secondary),
            )
            .selectable(false),
        );
        let temp_resp = show_borderless_slider(ui, |ui| {
            ui.add(
                Slider::new(
                    &mut state.agent.config.temperature,
                    AGENT_TEMPERATURE_MIN..=AGENT_TEMPERATURE_MAX,
                )
                .step_by(AGENT_TEMPERATURE_STEP as f64)
                .max_decimals(AGENT_TEMPERATURE_DECIMALS),
            )
        });
        if temp_resp.changed() {
            changed = true;
        }
    });

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = SPACING_XS;
        ui.add(
            Label::new(
                RichText::new(AGENT_MAX_TOKENS_LABEL)
                    .font(FontId::proportional(FONT_SIZE_SMALL))
                    .color(p.text_secondary),
            )
            .selectable(false),
        );
        let tokens_resp = show_borderless_slider(ui, |ui| {
            ui.add(Slider::new(
                &mut state.agent.config.max_tokens,
                AGENT_MAX_TOKENS_MIN..=AGENT_MAX_TOKENS_MAX,
            ))
        });
        if tokens_resp.changed() {
            changed = true;
        }
    });

    changed
}

fn draw_agent_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    show_spinner: bool,
    enabled: bool,
    primary: bool,
) -> bool {
    draw_agent_button_with_width(
        ui,
        id_salt,
        label,
        ui.available_width(),
        show_spinner,
        enabled,
        primary,
    )
}

fn draw_agent_button_with_width(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    width: f32,
    show_spinner: bool,
    enabled: bool,
    primary: bool,
) -> bool {
    let p = palette();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::empty()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, AGENT_CONTROL_HEIGHT), sense);
    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(("agent_btn_hover", id_salt)),
        enabled && response.hovered(),
    );
    let (base_bg, hover_bg, fg) = if primary {
        (p.text_accent, p.text_accent.gamma_multiply(0.85), p.bg_editor)
    } else {
        (
            p.bg_button_secondary,
            p.bg_button_secondary_hover,
            p.text_primary,
        )
    };
    let bg = base_bg.lerp_to_gamma(hover_bg, hover_fade);
    let bg = if enabled { bg } else { bg.gamma_multiply(0.6) };
    let fg = if enabled { fg } else { fg.gamma_multiply(0.7) };

    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(CORNER_RADIUS_SM), bg);

    let galley = painter.layout_no_wrap(
        label.to_owned(),
        FontId::proportional(FONT_SIZE_UI),
        fg,
    );
    let content_w = if show_spinner {
        ICON_SIZE_UI + SPACING_XS + galley.size().x
    } else {
        galley.size().x
    };
    let start_x = rect.center().x - content_w * 0.5;
    if show_spinner {
        let spinner_rect = Rect::from_center_size(
            Pos2::new(start_x + ICON_SIZE_UI * 0.5, rect.center().y),
            Vec2::splat(ICON_SIZE_UI),
        );
        let mut spinner_ui = ui.new_child(egui::UiBuilder::new().max_rect(spinner_rect));
        paint_spinner(&mut spinner_ui, ICON_SIZE_UI);
        let text_pos = Pos2::new(
            start_x + ICON_SIZE_UI + SPACING_XS,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    } else {
        let text_pos = Pos2::new(start_x, rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, fg);
    }

    enabled && response.clicked()
}

fn show_status_line(ui: &mut egui::Ui, state: &WorkspaceState) {
    let p = palette();
    let color = match state.agent.status_kind {
        AgentStatusKind::Idle => p.text_secondary,
        AgentStatusKind::Busy => p.text_accent,
        AgentStatusKind::Success => p.syntax_comment,
        AgentStatusKind::Error => return,
    };
    let text = state.agent.status_message.as_str();

    Frame::new()
        .fill(p.bg_input)
        .stroke(Stroke::new(STROKE_WIDTH_THIN, p.bg_divider))
        .corner_radius(CornerRadius::same(CORNER_RADIUS_SM))
        .inner_margin(Margin::same(SPACING_SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                Label::new(
                    RichText::new(text)
                        .font(FontId::proportional(FONT_SIZE_SMALL))
                        .color(color),
                )
                .wrap(),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use crate::models::settings::ThemeMode;
    use egui::RawInput;

    #[test]
    fn agent_button_advances_cursor_without_overlapping_next_widget() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);

        let mut next_label_top = 0.0_f32;
        let mut cursor_after_button = 0.0_f32;
        let mut button_start_top = 0.0_f32;

        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(256.0, 512.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            ui.spacing_mut().item_spacing.y = SPACING_SM;
            button_start_top = ui.cursor().top();
            let _ = draw_agent_button(ui, "test_btn", "Test & Load Models", false, true, false);
            cursor_after_button = ui.cursor().top();
            let resp = ui.label("Model");
            next_label_top = resp.rect.top();
        });
        out.textures_delta.clear();

        let expected_bottom = button_start_top + AGENT_CONTROL_HEIGHT;
        assert!(cursor_after_button >= expected_bottom + SPACING_SM - 1.0);
        assert!(next_label_top >= expected_bottom + SPACING_SM - 1.0);
    }
}
