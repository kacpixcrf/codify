use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_MD, CORNER_RADIUS_SM, FIND_COUNTER_WIDTH, FIND_EDIT_MIN_WIDTH,
    FIND_INPUT_MIN_WIDTH, FIND_SEARCH_TOGGLES_COUNT, FIND_WIDGET_MIN_WIDTH, FIND_WIDGET_WIDTH,
    SPACING_SM, SPACING_XS, SPACING_XXS,
};
use crate::i18n::en::{
    FIND_NO_RESULTS, FIND_PLACEHOLDER, REPLACE_PLACEHOLDER, TOOLTIP_CLOSE_FIND,
    TOOLTIP_FIND_IN_SELECTION, TOOLTIP_MATCH_CASE, TOOLTIP_NEXT_MATCH, TOOLTIP_PRESERVE_CASE,
    TOOLTIP_PREVIOUS_MATCH, TOOLTIP_REGEX, TOOLTIP_REPLACE_ALL, TOOLTIP_REPLACE_NEXT,
    TOOLTIP_TOGGLE_REPLACE, TOOLTIP_WHOLE_WORD,
};
use crate::state::workspace::WorkspaceState;
use crate::ui::icons::ui::{UiIcon, ui_icon_image, ui_icon_image_rotated};
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::menu_shadow;
use crate::utils::fade::{animate_hover_fade, animate_overlay_fade};
use egui::{
    Align, CornerRadius, Frame, Id, Key, Label, Layout, Margin, Order, Pos2, Rect, Response,
    RichText, Sense, Stroke, TextEdit, Vec2,
};
use std::f32::consts::FRAC_PI_2;

pub fn show_find_replace_overlay(
    ctx: &egui::Context,
    editor_rect: Rect,
    state: &mut WorkspaceState,
) {
    let overlay_blocked = state.modal.is_open() || state.menus.is_any_open();
    let fade_id = Id::unique("codify_find_replace_fade");
    if state.find.is_open
        && !overlay_blocked
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape))
    {
        state.find.close();
        state.pending_editor_focus = true;
    }

    let is_open = state.find.is_open;
    let interactive = is_open && !overlay_blocked;
    let fade = animate_overlay_fade(ctx, fade_id, is_open);
    if !is_open && fade <= 0.0 {
        return;
    }
    let card_margin = SPACING_XS;
    let outer_width =
        (editor_rect.width() - SPACING_SM * 2.0).clamp(FIND_WIDGET_MIN_WIDTH, FIND_WIDGET_WIDTH);
    let inner_width = (outer_width - card_margin * 2.0).max(FIND_WIDGET_MIN_WIDTH);
    let anchor_pos = Pos2::new(
        (editor_rect.right() - outer_width - SPACING_SM).max(editor_rect.left() + SPACING_SM),
        editor_rect.top() + SPACING_XS,
    );
    let button_size = ICON_SIZE_UI + SPACING_XS;
    let input_frame_pad_x = SPACING_XS * 2.0;
    let count_text = state.find.counter_label();

    let mut recompute = false;
    let mut step_next = false;
    let mut step_prev = false;
    let mut do_replace_next = false;
    let mut do_replace_all = false;
    let mut toggle_selection = false;
    let mut close_find = false;

    egui::Area::new(Id::unique("codify_find_replace_widget"))
        .order(Order::Middle)
        .interactable(interactive)
        .fade_in(false)
        .fixed_pos(anchor_pos)
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            Frame::new()
                .fill(palette().bg_menu)
                .stroke(Stroke::NONE)
                .shadow(menu_shadow())
                .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
                .inner_margin(Margin::same(card_margin as i8))
                .show(ui, |ui| {
                    ui.set_width(inner_width);
                    let body_font = egui::TextStyle::Body.resolve(ui.style());
                    let text_color = palette().text_secondary;
                    let counter_width = ui.fonts_mut(|fonts| {
                        let base_w = fonts
                            .layout_no_wrap(
                                FIND_NO_RESULTS.to_owned(),
                                body_font.clone(),
                                text_color,
                            )
                            .size()
                            .x;
                        let current_w = if count_text == FIND_NO_RESULTS {
                            base_w
                        } else {
                            fonts
                                .layout_no_wrap(count_text.clone(), body_font, text_color)
                                .size()
                                .x
                        };
                        base_w.max(current_w).ceil().max(FIND_COUNTER_WIDTH)
                    });
                    let row_controls_width =
                        button_size * 5.0 + input_frame_pad_x + counter_width + SPACING_XS * 6.0;
                    let input_width = (inner_width - row_controls_width).max(FIND_INPUT_MIN_WIDTH);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACING_XS;
                        let chevron_t = animate_hover_fade(
                            ctx,
                            ui.make_persistent_id("find_replace_chevron_rot"),
                            state.find.show_replace,
                        );
                        if draw_rotated_icon_toggle(
                            ui,
                            UiIcon::ChevronRight,
                            chevron_t * FRAC_PI_2,
                            TOOLTIP_TOGGLE_REPLACE,
                            "find_toggle_replace",
                        )
                        .clicked()
                        {
                            state.find.show_replace = !state.find.show_replace;
                        }

                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = SPACING_XS;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACING_XS;

                                Frame::new()
                                    .fill(palette().bg_input)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(CORNER_RADIUS_SM))
                                    .inner_margin(Margin::symmetric(
                                        SPACING_XS as i8,
                                        SPACING_XXS as i8,
                                    ))
                                    .show(ui, |ui| {
                                        ui.set_width(input_width);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = SPACING_XXS;
                                            let toggles_w = (button_size + SPACING_XXS)
                                                * FIND_SEARCH_TOGGLES_COUNT;
                                            let edit_w = (input_width - toggles_w)
                                                .max(FIND_EDIT_MIN_WIDTH);
                                            let resp = ui.add(
                                                TextEdit::singleline(&mut state.find.query)
                                                    .desired_width(edit_w)
                                                    .frame(Frame::NONE)
                                                    .return_key(None)
                                                    .interactive(interactive)
                                                    .hint_text(
                                                        RichText::new(FIND_PLACEHOLDER)
                                                            .color(palette().text_muted),
                                                    ),
                                            );
                                            if !interactive && resp.has_focus() {
                                                resp.surrender_focus();
                                            }
                                            if interactive && resp.changed() {
                                                recompute = true;
                                            }
                                            if interactive && state.find.focus_find_requested {
                                                resp.request_focus();
                                                state.find.focus_find_requested = false;
                                            }
                                            if interactive
                                                && resp.has_focus()
                                                && ui.input(|i| i.key_pressed(Key::Enter))
                                            {
                                                if ui.input(|i| i.modifiers.shift) {
                                                    step_prev = true;
                                                } else {
                                                    step_next = true;
                                                }
                                            }

                                            if draw_icon_toggle(
                                                ui,
                                                UiIcon::MatchCase,
                                                state.find.match_case,
                                                TOOLTIP_MATCH_CASE,
                                                "find_case",
                                            )
                                            .clicked()
                                            {
                                                state.find.match_case = !state.find.match_case;
                                                recompute = true;
                                            }
                                            if draw_icon_toggle(
                                                ui,
                                                UiIcon::WholeWord,
                                                state.find.whole_word,
                                                TOOLTIP_WHOLE_WORD,
                                                "find_word",
                                            )
                                            .clicked()
                                            {
                                                state.find.whole_word = !state.find.whole_word;
                                                recompute = true;
                                            }
                                            if draw_icon_toggle(
                                                ui,
                                                UiIcon::Regex,
                                                state.find.use_regex,
                                                TOOLTIP_REGEX,
                                                "find_regex",
                                            )
                                            .clicked()
                                            {
                                                state.find.use_regex = !state.find.use_regex;
                                                recompute = true;
                                            }
                                        });
                                    });

                                ui.add_sized(
                                    Vec2::new(counter_width, button_size),
                                    Label::new(
                                        RichText::new(&count_text).color(palette().text_secondary),
                                    )
                                    .selectable(false),
                                );

                                if draw_icon_toggle(
                                    ui,
                                    UiIcon::ArrowUp,
                                    false,
                                    TOOLTIP_PREVIOUS_MATCH,
                                    "find_prev",
                                )
                                .clicked()
                                {
                                    step_prev = true;
                                }
                                if draw_icon_toggle(
                                    ui,
                                    UiIcon::ArrowDown,
                                    false,
                                    TOOLTIP_NEXT_MATCH,
                                    "find_next",
                                )
                                .clicked()
                                {
                                    step_next = true;
                                }
                                if draw_icon_toggle(
                                    ui,
                                    UiIcon::SelectionSearch,
                                    state.find.in_selection,
                                    TOOLTIP_FIND_IN_SELECTION,
                                    "find_in_sel",
                                )
                                .clicked()
                                {
                                    toggle_selection = true;
                                }
                                if draw_icon_toggle(
                                    ui,
                                    UiIcon::Close,
                                    false,
                                    TOOLTIP_CLOSE_FIND,
                                    "find_close",
                                )
                                .clicked()
                                {
                                    close_find = true;
                                }
                            });

                            if state.find.show_replace {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACING_XS;
                                    Frame::new()
                                        .fill(palette().bg_input)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(CORNER_RADIUS_SM))
                                        .inner_margin(Margin::symmetric(
                                            SPACING_XS as i8,
                                            SPACING_XXS as i8,
                                        ))
                                        .show(ui, |ui| {
                                            ui.set_width(input_width);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = SPACING_XXS;
                                                let toggle_w = button_size + SPACING_XXS;
                                                let edit_w = (input_width - toggle_w)
                                                    .max(FIND_EDIT_MIN_WIDTH);
                                                let resp = ui.add(
                                                    TextEdit::singleline(
                                                        &mut state.find.replace_value,
                                                    )
                                                    .desired_width(edit_w)
                                                    .frame(Frame::NONE)
                                                    .return_key(None)
                                                    .interactive(interactive)
                                                    .hint_text(
                                                        RichText::new(REPLACE_PLACEHOLDER)
                                                            .color(palette().text_muted),
                                                    ),
                                                );
                                                if !interactive && resp.has_focus() {
                                                    resp.surrender_focus();
                                                }
                                                if interactive && state.find.focus_replace_requested
                                                {
                                                    resp.request_focus();
                                                    state.find.focus_replace_requested = false;
                                                }
                                                if interactive
                                                    && resp.has_focus()
                                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                                {
                                                    do_replace_next = true;
                                                }

                                                if draw_icon_toggle(
                                                    ui,
                                                    UiIcon::PreserveCase,
                                                    state.find.preserve_case,
                                                    TOOLTIP_PRESERVE_CASE,
                                                    "replace_preserve_case",
                                                )
                                                .clicked()
                                                {
                                                    state.find.preserve_case =
                                                        !state.find.preserve_case;
                                                }
                                            });
                                        });

                                    if draw_icon_toggle(
                                        ui,
                                        UiIcon::Replace,
                                        false,
                                        TOOLTIP_REPLACE_NEXT,
                                        "replace_one",
                                    )
                                    .clicked()
                                    {
                                        do_replace_next = true;
                                    }
                                    if draw_icon_toggle(
                                        ui,
                                        UiIcon::ReplaceAll,
                                        false,
                                        TOOLTIP_REPLACE_ALL,
                                        "replace_all",
                                    )
                                    .clicked()
                                    {
                                        do_replace_all = true;
                                    }
                                });
                            }

                            if let Some(err) = &state.find.error_message {
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.add(
                                        Label::new(RichText::new(err).color(palette().error_text))
                                            .wrap()
                                            .selectable(false),
                                    );
                                });
                            }
                        });
                    });
                });
        });

    if !interactive {
        return;
    }

    if close_find {
        state.find.close();
        state.pending_editor_focus = true;
        return;
    }
    if toggle_selection {
        if let Some(tab) = state.tabs.active_tab() {
            state.find.toggle_in_selection(&tab.buffer);
        }
    } else if recompute {
        state.recompute_find_for_active();
    }
    if step_next {
        state.step_find_next();
    } else if step_prev {
        state.step_find_prev();
    }
    if do_replace_next {
        state.replace_next_match();
    } else if do_replace_all {
        state.replace_all_matches();
    }
}

fn draw_rotated_icon_toggle(
    ui: &mut egui::Ui,
    icon: UiIcon,
    angle_rad: f32,
    tooltip: &str,
    id_salt: &str,
) -> Response {
    draw_icon_toggle_inner(ui, icon, false, angle_rad, tooltip, id_salt)
}

fn draw_icon_toggle(
    ui: &mut egui::Ui,
    icon: UiIcon,
    active: bool,
    tooltip: &str,
    id_salt: &str,
) -> Response {
    draw_icon_toggle_inner(ui, icon, active, 0.0, tooltip, id_salt)
}

fn draw_icon_toggle_inner(
    ui: &mut egui::Ui,
    icon: UiIcon,
    active: bool,
    angle_rad: f32,
    tooltip: &str,
    id_salt: &str,
) -> Response {
    let size = Vec2::splat(ICON_SIZE_UI + SPACING_XS);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_text(tooltip);
    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(("find_toggle_hover", id_salt)),
        response.hovered() && !active,
    );
    if active {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_active_row,
        );
    } else if hover_fade > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_hover.gamma_multiply(hover_fade),
        );
    }
    let tint = if active || response.hovered() {
        palette().text_bright
    } else {
        palette().text_primary
    };
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE_UI));
    if angle_rad != 0.0 {
        ui_icon_image_rotated(icon, ICON_SIZE_UI, tint, angle_rad).paint_at(ui, icon_rect);
    } else {
        ui_icon_image(icon, ICON_SIZE_UI, tint).paint_at(ui, icon_rect);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::settings::ThemeMode;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::RawInput;

    fn collect_rects(shape: &egui::Shape, out: &mut Vec<(Rect, egui::Color32, CornerRadius)>) {
        match shape {
            egui::Shape::Rect(r) => out.push((r.rect, r.fill, r.corner_radius)),
            egui::Shape::Vec(shapes) => {
                for inner in shapes {
                    collect_rects(inner, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn find_widget_fills_width_without_right_side_gap() {
        let ctx = egui::Context::default();
        crate::ui::icons::register_image_loaders(&ctx);
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, 16.0, 16.0);

        let mut state = WorkspaceState::default();
        state.find.is_open = true;
        state.find.show_replace = true;

        let editor_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 512.0));
        let mut time = 0.0;
        let mut last_shapes = Vec::new();
        for _ in 0..16 {
            time += 1.0 / 64.0;
            let mut out = ctx.run_ui(
                RawInput {
                    screen_rect: Some(editor_rect),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    show_find_replace_overlay(ui.ctx(), editor_rect, &mut state);
                },
            );
            out.textures_delta.clear();
            last_shapes = out.shapes;
        }

        let mut rects = Vec::new();
        for clipped in &last_shapes {
            collect_rects(&clipped.shape, &mut rects);
        }

        let expected_card_right = editor_rect.right() - SPACING_SM;
        let expected_card_left = expected_card_right - FIND_WIDGET_WIDTH;
        let card_rect = rects
            .iter()
            .find(|(rect, fill, radius)| {
                fill.a() > 0
                    && *radius == CornerRadius::same(CORNER_RADIUS_MD)
                    && rect.width() >= FIND_WIDGET_MIN_WIDTH
            })
            .map(|(rect, _, _)| *rect)
            .unwrap_or(Rect::from_min_max(
                Pos2::new(expected_card_left, editor_rect.top() + SPACING_XS),
                Pos2::new(expected_card_right, editor_rect.top() + SPACING_XS + 64.0),
            ));

        let input_rects: Vec<Rect> = rects
            .iter()
            .filter(|(rect, fill, radius)| {
                fill.a() > 0
                    && *radius == CornerRadius::same(CORNER_RADIUS_SM)
                    && rect.width() >= FIND_INPUT_MIN_WIDTH
            })
            .map(|(rect, _, _)| *rect)
            .collect();
        assert_eq!(input_rects.len(), 2, "expected find and replace input frames");
        assert!(
            (input_rects[0].left() - input_rects[1].left()).abs() <= 0.5
                && (input_rects[0].right() - input_rects[1].right()).abs() <= 0.5,
            "input frames misaligned: {input_rects:?}"
        );

        let right_most_icon = rects
            .iter()
            .filter(|(rect, fill, _)| {
                fill.a() > 0 && (rect.width() - ICON_SIZE_UI).abs() <= 0.5
            })
            .map(|(rect, _, _)| rect.right())
            .fold(f32::NEG_INFINITY, f32::max);

        let right_gap = card_rect.right() - right_most_icon;
        assert!(
            (0.0..=SPACING_SM).contains(&right_gap),
            "unexpected right gap {right_gap} (card={card_rect:?}, right_icon={right_most_icon})"
        );
        assert!(
            (card_rect.right() - expected_card_right).abs() <= 1.0,
            "card right edge drifted: {} vs expected {}",
            card_rect.right(),
            expected_card_right
        );
    }
}
