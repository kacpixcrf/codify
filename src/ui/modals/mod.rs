pub mod delete_confirm;
pub mod global_search;
pub mod go_to_line;
pub mod quick_open;
pub mod settings_modal;
pub mod unsaved_changes;

use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_MD, CORNER_RADIUS_SM, MODAL_BUTTON_MIN_WIDTH, MODAL_MAX_WIDTH, SPACING_LG,
    SPACING_MD, SPACING_SM, SPACING_XS,
};
use crate::state::modal::ActiveModal;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{modal_shadow, window_corner_radius};
use crate::utils::fade::{animate_hover_fade, animate_overlay_fade, resolve_overlay_snapshot};
use egui::{
    Align, Align2, CornerRadius, Frame, Id, Key, Label, Layout, Margin, Order, Popup, Response,
    RichText, Sense, Stroke, Vec2,
};

pub struct ModalFrameState {
    pub fade: f32,
    pub interactive: bool,
    pub just_opened: bool,
    pub backdrop_clicked: bool,
    pub popup_was_open: bool,
    pub enter_pressed: bool,
    pub esc_pressed: bool,
}

pub struct ModalCardSpec<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub detail: Option<&'a str>,
    pub buttons: &'a [(&'a str, usize)],
    pub focused_button: usize,
}

fn modal_card_id(modal: &ActiveModal) -> Option<Id> {
    match modal {
        ActiveModal::None => None,
        ActiveModal::UnsavedChanges { .. } => Some(Id::unique("codify_unsaved_changes_modal")),
        ActiveModal::DeleteConfirm { .. } => Some(Id::unique("codify_delete_confirm_modal")),
        ActiveModal::Settings { .. } => Some(Id::unique("codify_settings_modal")),
        ActiveModal::QuickOpen => Some(Id::unique("codify_quick_open_modal")),
        ActiveModal::GlobalSearch => Some(Id::unique("codify_global_search_modal")),
        ActiveModal::GoToLine => Some(Id::unique("codify_go_to_line_modal")),
    }
}

pub fn show_active_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let fade_id = Id::unique("codify_modal_fade");
    let snapshot_id = Id::unique("codify_modal_snapshot");
    let was_open_id = Id::unique("codify_modal_was_open");
    let popup_was_open_id = Id::unique("codify_modal_popup_was_open");

    let is_open = state.modal.is_open();
    let card_sized = modal_card_id(&state.modal)
        .map(|id| ctx.data(|d| d.get_temp::<bool>(id.with("sized"))).unwrap_or(false))
        .unwrap_or(true);
    let fade_target = is_open && card_sized;
    let was_open = ctx
        .data(|d| d.get_temp::<bool>(was_open_id))
        .unwrap_or(false);
    let popup_was_open = ctx
        .data(|d| d.get_temp::<bool>(popup_was_open_id))
        .unwrap_or(false);
    let just_opened = is_open && !was_open;
    ctx.data_mut(|d| d.insert_temp(was_open_id, is_open));

    let fade = animate_overlay_fade(ctx, fade_id, fade_target);
    let active_opt = if is_open { Some(&state.modal) } else { None };
    let Some(display_modal) = resolve_overlay_snapshot(ctx, snapshot_id, active_opt, fade) else {
        ctx.data_mut(|d| d.insert_temp(popup_was_open_id, false));
        return;
    };

    let screen = ctx.content_rect();
    let mut backdrop_clicked = false;
    let backdrop_resp = egui::Area::new(Id::unique("codify_modal_backdrop"))
        .order(Order::Middle)
        .interactable(is_open)
        .fade_in(false)
        .fixed_pos(screen.min)
        .default_size(screen.size())
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            let sense = if is_open {
                Sense::click()
            } else {
                Sense::empty()
            };
            let (_, resp) = ui.allocate_exact_size(screen.size(), sense);
            backdrop_clicked = resp.clicked();
            ui.painter().rect_filled(
                screen,
                CornerRadius::same(window_corner_radius(state.is_maximized)),
                palette().bg_modal_backdrop,
            );
        });
    ctx.move_to_top(backdrop_resp.response.layer_id);

    let is_settings = matches!(state.modal, ActiveModal::Settings { .. });
    let is_self_handled = matches!(
        state.modal,
        ActiveModal::QuickOpen | ActiveModal::GlobalSearch | ActiveModal::GoToLine
    );
    let popup_open_now = Popup::is_any_open(ctx);
    let (enter_pressed, esc_pressed) = if is_open {
        if is_self_handled {
            (false, false)
        } else if is_settings {
            let esc = if popup_open_now {
                false
            } else {
                ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape))
            };
            (false, esc)
        } else {
            let (tab_next, tab_prev, enter, esc) = ctx.input_mut(|input| {
                let tab = input.consume_key(egui::Modifiers::NONE, Key::Tab);
                let shift_tab = input.consume_key(egui::Modifiers::SHIFT, Key::Tab);
                let enter = input.consume_key(egui::Modifiers::NONE, Key::Enter);
                let esc = input.consume_key(egui::Modifiers::NONE, Key::Escape);
                (tab, shift_tab, enter, esc)
            });

            if tab_prev {
                state.modal.focus_prev();
            } else if tab_next {
                state.modal.focus_next();
            }
            (enter, esc)
        }
    } else {
        (false, false)
    };

    let frame = ModalFrameState {
        fade,
        interactive: is_open,
        just_opened,
        backdrop_clicked,
        popup_was_open,
        enter_pressed,
        esc_pressed,
    };

    let display_card_id = modal_card_id(&display_modal);
    match display_modal {
        ActiveModal::None => {}
        ActiveModal::UnsavedChanges {
            file_name,
            focused_button,
            ..
        } => {
            unsaved_changes::show_unsaved_changes_modal(
                ctx,
                state,
                &file_name,
                focused_button,
                &frame,
                actions,
            );
        }
        ActiveModal::DeleteConfirm {
            target_name,
            permanent,
            focused_button,
            ..
        } => {
            delete_confirm::show_delete_confirm_modal(
                ctx,
                state,
                &target_name,
                permanent,
                focused_button,
                &frame,
            );
        }
        ActiveModal::Settings { category } => {
            settings_modal::show_settings_modal(ctx, state, category, &frame, actions);
        }
        ActiveModal::QuickOpen => {
            quick_open::show_quick_open_modal(ctx, state, &frame);
        }
        ActiveModal::GlobalSearch => {
            global_search::show_global_search_modal(ctx, state, &frame);
        }
        ActiveModal::GoToLine => {
            go_to_line::show_go_to_line_modal(ctx, state, &frame);
        }
    }

    if let Some(id) = display_card_id {
        ctx.data_mut(|d| d.insert_temp(id.with("sized"), true));
        if is_open && !card_sized {
            ctx.request_repaint();
        }
    }

    let popup_open_after = Popup::is_any_open(ctx);
    ctx.data_mut(|d| d.insert_temp(popup_was_open_id, popup_open_after));
}

pub fn show_centered_modal_card(
    ctx: &egui::Context,
    spec: &ModalCardSpec<'_>,
    frame: &ModalFrameState,
) -> Option<usize> {
    let mut activated = None;

    let card_resp = egui::Area::new(Id::unique(spec.id))
        .order(Order::Tooltip)
        .interactable(frame.interactive)
        .fade_in(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_opacity(frame.fade);
            let width = (ctx.content_rect().width() - SPACING_MD * 2.0).min(MODAL_MAX_WIDTH);
            Frame::new()
                .fill(palette().bg_modal)
                .stroke(Stroke::NONE)
                .shadow(modal_shadow())
                .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
                .inner_margin(Margin::same(SPACING_MD as i8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.with_layout(Layout::top_down(Align::Center), |ui| {
                        ui.add(
                            Label::new(RichText::new(spec.title).strong().color(palette().text_bright))
                                .selectable(false)
                                .wrap(),
                        );
                        ui.add_space(SPACING_SM);
                        ui.add(
                            Label::new(RichText::new(spec.body).color(palette().text_primary))
                                .selectable(false)
                                .wrap(),
                        );
                        if let Some(detail_text) = spec.detail {
                            ui.add_space(SPACING_XS);
                            ui.add(
                                Label::new(RichText::new(detail_text).color(palette().text_secondary))
                                    .selectable(false)
                                    .wrap(),
                            );
                        }
                        ui.add_space(SPACING_MD);

                        ui.horizontal(|ui| {
                            let total_gap =
                                SPACING_SM * (spec.buttons.len().saturating_sub(1) as f32);
                            let btn_widths: Vec<f32> = spec
                                .buttons
                                .iter()
                                .map(|(label, _)| {
                                    let galley = ui.painter().layout_no_wrap(
                                        (*label).to_owned(),
                                        egui::FontId::proportional(FONT_SIZE_UI),
                                        palette().text_primary,
                                    );
                                    (galley.size().x + SPACING_MD * 2.0)
                                        .max(MODAL_BUTTON_MIN_WIDTH)
                                })
                                .collect();
                            let group_w: f32 = btn_widths.iter().sum::<f32>() + total_gap;
                            let lead = ((ui.available_width() - group_w) * 0.5).max(0.0);
                            if lead > 0.0 {
                                ui.add_space(lead);
                            }

                            for (pos, ((label, action_idx), btn_w)) in
                                spec.buttons.iter().zip(btn_widths.iter()).enumerate()
                            {
                                let resp = draw_modal_button(
                                    ui,
                                    label,
                                    *btn_w,
                                    pos == spec.focused_button,
                                    frame.interactive,
                                );
                                if frame.interactive && resp.clicked() {
                                    activated = Some(*action_idx);
                                }
                                if pos + 1 < spec.buttons.len() {
                                    ui.add_space(SPACING_SM);
                                }
                            }
                        });
                    });
                });
        });
    ctx.move_to_top(card_resp.response.layer_id);

    activated
}

fn draw_modal_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    is_focused: bool,
    interactive: bool,
) -> Response {
    let height = SPACING_LG;
    let sense = if interactive {
        Sense::click()
    } else {
        Sense::empty()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(("modal_btn_hover", label)),
        interactive && response.hovered(),
    );
    let base_bg = if is_focused {
        palette().bg_button_focus
    } else {
        palette().bg_button_secondary
    };
    let bg = base_bg.lerp_to_gamma(palette().bg_button_secondary_hover, hover_fade);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(CORNER_RADIUS_SM), bg);
    let text_color = if is_focused || (interactive && response.hovered()) {
        palette().text_bright
    } else {
        palette().text_primary
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(FONT_SIZE_UI),
        text_color,
    );
    let text_pos = egui::Pos2::new(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, text_color);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::layout::{
        ACTIVITY_BAR_WIDTH, SETTINGS_MODAL_HEIGHT, SETTINGS_MODAL_MAX_WIDTH, SETTINGS_NAV_WIDTH,
        STROKE_WIDTH_THIN, WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH, WINDOW_MIN_HEIGHT,
        WINDOW_MIN_WIDTH,
    };
    use crate::i18n::app_display_name;
    use crate::i18n::en::{
        APP_AUTHOR, APP_VERSION, SETTINGS_ABOUT_APP_NAME_LABEL, SETTINGS_ABOUT_AUTHOR_LABEL,
        SETTINGS_ABOUT_VERSION_LABEL, SETTINGS_AUTO_SAVE_LABEL, SETTINGS_CAT_ABOUT,
        SETTINGS_CAT_APPEARANCE, SETTINGS_CAT_EDITOR, SETTINGS_CAT_GENERAL, SETTINGS_TITLE,
    };
    use crate::models::settings::SettingsCategory;
    use crate::ui::icons::register_image_loaders;
    use crate::ui::layout::activity_bar::show_activity_bar;
    use crate::ui::theme::style::{apply_theme, configure_fonts};
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};

    struct ModalHarness {
        ctx: egui::Context,
        state: WorkspaceState,
        time: f64,
    }

    impl ModalHarness {
        fn new() -> Self {
            let ctx = egui::Context::default();
            register_image_loaders(&ctx);
            configure_fonts(&ctx);
            let state = WorkspaceState::default();
            apply_theme(
                &ctx,
                state.settings.theme,
                state.settings.ui_font_size,
                state.settings.editor_font_size,
            );
            Self {
                ctx,
                state,
                time: 0.0,
            }
        }

        fn run_frames(&mut self, size: Vec2, events: Vec<Event>, frames: usize) {
            let mut first = true;
            for _ in 0..frames {
                self.time += 1.0 / 64.0;
                let mut actions = Vec::new();
                let raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    time: Some(self.time),
                    events: if first {
                        first = false;
                        events.clone()
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                };
                let mut out = self.ctx.run_ui(raw, |ui| {
                    let ctx = ui.ctx().clone();
                    let _ = show_activity_bar(ui, &mut self.state);
                    show_active_modal(&ctx, &mut self.state, &mut actions);
                });
                out.textures_delta.clear();
            }
        }

        fn click_at(&mut self, size: Vec2, pos: Pos2) {
            self.run_frames(
                size,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
                1,
            );
            self.run_frames(
                size,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
                1,
            );
        }
    }

    #[test]
    fn settings_and_confirm_modals_render_and_interact_without_deadlock() {
        let mut harness = ModalHarness::new();
        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT);
        harness.run_frames(size, Vec::new(), 2);

        let settings_btn = Pos2::new(
            ACTIVITY_BAR_WIDTH * 0.5,
            WINDOW_DEFAULT_HEIGHT - ACTIVITY_BAR_WIDTH * 0.5,
        );
        harness.click_at(size, settings_btn);
        assert_eq!(
            harness.state.modal,
            ActiveModal::Settings {
                category: SettingsCategory::General
            }
        );

        harness.run_frames(size, Vec::new(), 16);

        let modal_w =
            (WINDOW_DEFAULT_WIDTH - SPACING_LG * 2.0).clamp(0.0, SETTINGS_MODAL_MAX_WIDTH);
        let modal_h =
            (WINDOW_DEFAULT_HEIGHT - SPACING_LG * 2.0).clamp(0.0, SETTINGS_MODAL_HEIGHT);
        let modal_left = (WINDOW_DEFAULT_WIDTH - modal_w) * 0.5;
        let modal_top = (WINDOW_DEFAULT_HEIGHT - modal_h) * 0.5;
        let body_h = (modal_h - SPACING_LG - SPACING_MD - STROKE_WIDTH_THIN).max(0.0);
        let nav_count = SettingsCategory::ALL.len() as f32;
        let nav_total_h = nav_count * SPACING_LG + (nav_count - 1.0) * SPACING_XS;
        let nav_top_pad = ((body_h - SPACING_SM * 2.0 - nav_total_h) * 0.5).max(0.0);
        let first_nav_top =
            modal_top + SPACING_LG + SPACING_MD + STROKE_WIDTH_THIN + SPACING_SM + nav_top_pad;

        let editor_nav = Pos2::new(
            modal_left + SETTINGS_NAV_WIDTH * 0.5,
            first_nav_top + SPACING_LG + SPACING_XS + SPACING_LG * 0.5,
        );
        harness.click_at(size, editor_nav);
        assert_eq!(
            harness.state.modal,
            ActiveModal::Settings {
                category: SettingsCategory::Editor
            }
        );

        for category in SettingsCategory::ALL {
            harness.state.modal = ActiveModal::Settings { category };
            harness.run_frames(size, Vec::new(), 4);
        }

        let min_size = Vec2::new(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
        harness.run_frames(min_size, Vec::new(), 4);
        harness.run_frames(
            min_size,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            1,
        );
        assert_eq!(harness.state.modal, ActiveModal::None);

        harness.run_frames(min_size, Vec::new(), 16);
        harness.state.modal = ActiveModal::DeleteConfirm {
            target_paths: vec!["/tmp/example.txt".to_owned()],
            target_name: "example.txt".to_owned(),
            permanent: false,
            focused_button: 1,
        };
        harness.run_frames(size, Vec::new(), 4);
        harness.run_frames(
            size,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            1,
        );
        assert_eq!(harness.state.modal, ActiveModal::None);
    }

    #[test]
    fn modal_backdrop_and_card_fade_in_lockstep_from_first_open() {
        let mut harness = ModalHarness::new();
        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT);
        harness.run_frames(size, Vec::new(), 2);

        harness.state.modal = ActiveModal::DeleteConfirm {
            target_paths: vec!["/tmp/a.txt".to_owned()],
            target_name: "a.txt".to_owned(),
            permanent: false,
            focused_button: 1,
        };

        let mut frame_alphas: Vec<(u8, u8)> = Vec::new();
        for _ in 0..16 {
            harness.time += 1.0 / 64.0;
            let mut actions = Vec::new();
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(harness.time),
                ..Default::default()
            };
            let mut out = harness.ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                show_active_modal(&ctx, &mut harness.state, &mut actions);
            });
            let mut backdrop_a = 0u8;
            let mut card_a = 0u8;
            for clipped in &out.shapes {
                if let egui::Shape::Rect(rect_shape) = &clipped.shape {
                    if rect_shape.rect == Rect::from_min_size(Pos2::ZERO, size) {
                        backdrop_a = backdrop_a.max(rect_shape.fill.a());
                    } else if rect_shape.fill != egui::Color32::TRANSPARENT {
                        card_a = card_a.max(rect_shape.fill.a());
                    }
                }
            }
            out.textures_delta.clear();
            frame_alphas.push((backdrop_a, card_a));
        }

        assert_eq!(frame_alphas[0], (0, 0));
        let mut saw_partial = false;
        for (backdrop_a, card_a) in &frame_alphas[1..] {
            assert_eq!(*backdrop_a > 0, *card_a > 0);
            if *card_a > 0 && *card_a < 255 {
                saw_partial = true;
            }
        }
        assert!(saw_partial);
        assert_eq!(frame_alphas.last().map(|(_, c)| *c), Some(255));
    }

    #[test]
    fn settings_modal_fits_min_window_centers_layout_and_shows_cargo_about() {
        let mut harness = ModalHarness::new();
        let min_size = Vec2::new(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
        harness.state.modal = ActiveModal::Settings {
            category: SettingsCategory::About,
        };

        let mut last_shapes = Vec::new();
        for _ in 0..20 {
            harness.time += 1.0 / 64.0;
            let mut actions = Vec::new();
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, min_size)),
                time: Some(harness.time),
                ..Default::default()
            };
            let mut out = harness.ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                show_active_modal(&ctx, &mut harness.state, &mut actions);
            });
            last_shapes = out.shapes;
            out.textures_delta.clear();
        }

        let modal_h = (WINDOW_MIN_HEIGHT - SPACING_LG * 2.0).min(SETTINGS_MODAL_HEIGHT);
        let modal_top = (WINDOW_MIN_HEIGHT - modal_h) * 0.5;
        let modal_bottom = modal_top + modal_h;
        assert!(modal_top >= SPACING_LG - 0.5);
        assert!(modal_bottom <= WINDOW_MIN_HEIGHT - SPACING_LG + 0.5);

        let body_top = modal_top + SPACING_LG + SPACING_MD + STROKE_WIDTH_THIN;
        let header_center_y = modal_top + (SPACING_LG + SPACING_MD) * 0.5;
        let body_center_y = body_top + (modal_bottom - body_top) * 0.5;

        let mut header_title_center_y = None;
        let mut nav_centers = Vec::new();
        let mut app_name_y = None;
        let mut version_y = None;
        let mut author_y = None;
        let mut app_name_label_y = None;
        let mut version_label_y = None;
        let mut author_label_y = None;
        let app_display = app_display_name();

        for clipped in &last_shapes {
            if let egui::Shape::Text(text_shape) = &clipped.shape {
                let text = text_shape.galley.text();
                let center_y = text_shape.pos.y + text_shape.galley.size().y * 0.5;
                if text == SETTINGS_TITLE {
                    header_title_center_y = Some(center_y);
                } else if text == SETTINGS_CAT_GENERAL
                    || text == SETTINGS_CAT_EDITOR
                    || text == SETTINGS_CAT_APPEARANCE
                    || text == SETTINGS_CAT_ABOUT
                {
                    nav_centers.push(center_y);
                } else if text == SETTINGS_ABOUT_APP_NAME_LABEL {
                    app_name_label_y = Some(text_shape.pos.y);
                } else if text == app_display {
                    app_name_y = Some(text_shape.pos.y);
                } else if text == SETTINGS_ABOUT_VERSION_LABEL {
                    version_label_y = Some(text_shape.pos.y);
                } else if text == APP_VERSION {
                    version_y = Some(text_shape.pos.y);
                } else if text == SETTINGS_ABOUT_AUTHOR_LABEL {
                    author_label_y = Some(text_shape.pos.y);
                } else if text == APP_AUTHOR {
                    author_y = Some(text_shape.pos.y);
                }
            }
        }

        let title_cy = header_title_center_y.unwrap_or(-1.0);
        assert!((title_cy - header_center_y).abs() <= 2.0);
        assert_eq!(nav_centers.len(), SettingsCategory::ALL.len());
        let nav_mid_y = (nav_centers.iter().copied().fold(f32::INFINITY, f32::min)
            + nav_centers.iter().copied().fold(f32::NEG_INFINITY, f32::max))
            * 0.5;
        assert!((nav_mid_y - body_center_y).abs() <= 2.0);

        assert!(app_name_label_y.is_some());
        assert!(app_name_y.is_some());
        assert!(version_label_y.is_some());
        assert!(version_y.is_some());
        assert!(author_label_y.is_some());
        assert!(author_y.is_some());
        assert!(app_name_label_y.unwrap_or(f32::INFINITY) <= body_top + SPACING_MD + 4.0);
        assert!(app_name_label_y < version_label_y);
        assert!(version_label_y < author_label_y);
        assert!(app_name_y < version_y);
        assert!(version_y < author_y);
    }

    #[test]
    fn settings_category_switch_fades_out_swaps_and_fades_in() {
        let mut harness = ModalHarness::new();
        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT);
        harness.state.modal = ActiveModal::Settings {
            category: SettingsCategory::General,
        };
        harness.run_frames(size, Vec::new(), 20);

        harness.state.modal = ActiveModal::Settings {
            category: SettingsCategory::About,
        };

        let mut saw_fading_old = false;
        let mut saw_fading_new = false;
        let mut final_new_alpha = 0u8;

        for _ in 0..32 {
            harness.time += 1.0 / 64.0;
            let mut actions = Vec::new();
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some(harness.time),
                ..Default::default()
            };
            let mut out = harness.ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                show_active_modal(&ctx, &mut harness.state, &mut actions);
            });
            for clipped in &out.shapes {
                if let egui::Shape::Text(text_shape) = &clipped.shape {
                    let text = text_shape.galley.text();
                    let alpha = text_shape
                        .galley
                        .rows
                        .first()
                        .and_then(|placed| placed.row.visuals.mesh.vertices.first())
                        .map(|vertex| vertex.color.a())
                        .unwrap_or_else(|| text_shape.fallback_color.a());
                    if text == SETTINGS_AUTO_SAVE_LABEL && alpha > 0 && alpha < 255 {
                        saw_fading_old = true;
                    }
                    if text == SETTINGS_ABOUT_APP_NAME_LABEL {
                        if alpha > 0 && alpha < 255 {
                            saw_fading_new = true;
                        }
                        final_new_alpha = alpha;
                    }
                }
            }
            out.textures_delta.clear();
        }

        assert!(saw_fading_old);
        assert!(saw_fading_new);
        assert_eq!(final_new_alpha, 255);
    }
}
