use crate::constants::editor::{
    FONT_SIZE_EDITOR_MAX, FONT_SIZE_EDITOR_MIN, FONT_SIZE_EDITOR_STEP, FONT_SIZE_MODAL_HEADER,
    FONT_SIZE_UI, FONT_SIZE_UI_MAX, FONT_SIZE_UI_MIN, FONT_SIZE_UI_STEP, LINE_HEIGHT_MAX,
    LINE_HEIGHT_MIN, LINE_HEIGHT_STEP, TAB_SIZE, TAB_SIZE_LARGE,
};
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_MD, CORNER_RADIUS_SM, DIVIDER_THICKNESS, SETTINGS_CONTROL_WIDTH,
    SETTINGS_MODAL_HEIGHT, SETTINGS_MODAL_MAX_WIDTH, SETTINGS_NAV_WIDTH, SPACING_LG, SPACING_MD,
    SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN,
};
use crate::i18n::app_display_name;
use crate::i18n::en::{
    APP_AUTHOR, APP_VERSION, SETTINGS_ABOUT_APP_NAME_LABEL, SETTINGS_ABOUT_AUTHOR_LABEL,
    SETTINGS_ABOUT_CHECK_UPDATES_BUTTON, SETTINGS_ABOUT_OPEN_CONFIG_BUTTON,
    SETTINGS_ABOUT_SESSION_PATH_LABEL, SETTINGS_ABOUT_SETTINGS_PATH_LABEL,
    SETTINGS_ABOUT_VERSION_LABEL, SETTINGS_AUTO_CLOSE_DESC, SETTINGS_AUTO_CLOSE_LABEL,
    SETTINGS_AUTO_SAVE_DESC, SETTINGS_AUTO_SAVE_LABEL, SETTINGS_CAT_ABOUT,
    SETTINGS_CAT_APPEARANCE, SETTINGS_CAT_EDITOR, SETTINGS_CAT_GENERAL,
    SETTINGS_CLEAR_RECENT_BUTTON, SETTINGS_EDITOR_FONT_SIZE_DESC,
    SETTINGS_EDITOR_FONT_SIZE_LABEL, SETTINGS_LINE_HEIGHT_DESC, SETTINGS_LINE_HEIGHT_LABEL,
    SETTINGS_LINE_NUMBERS_DESC, SETTINGS_LINE_NUMBERS_LABEL, SETTINGS_RECENT_FOLDERS_DESC,
    SETTINGS_RECENT_FOLDERS_LABEL, SETTINGS_RESET_SETTING, SETTINGS_RESET_SIDEBAR_BUTTON,
    SETTINGS_SHOW_TOASTS_DESC, SETTINGS_SHOW_TOASTS_LABEL, SETTINGS_SHOW_WELCOME_DESC,
    SETTINGS_SHOW_WELCOME_LABEL, SETTINGS_SIDEBAR_WIDTH_DESC,
    SETTINGS_SIDEBAR_WIDTH_LABEL, SETTINGS_TAB_SIZE_DESC, SETTINGS_TAB_SIZE_LABEL,
    SETTINGS_THEME_DARK, SETTINGS_THEME_DESC, SETTINGS_THEME_LABEL, SETTINGS_THEME_LIGHT,
    SETTINGS_TITLE, SETTINGS_UI_FONT_SIZE_DESC, SETTINGS_UI_FONT_SIZE_LABEL,
    SETTINGS_WORD_WRAP_DESC, SETTINGS_WORD_WRAP_LABEL,
    TOOLTIP_CLOSE_SETTINGS, TOOLTIP_SETTING_ACTIONS, UNIT_PX_SUFFIX, UPDATE_STATUS_CHECKING,
    UPDATE_STATUS_DOWNLOADING_PREFIX, UPDATE_STATUS_INSTALLING, UPDATE_STATUS_RESTARTING_PREFIX,
    UPDATE_STATUS_UP_TO_DATE, UPDATE_TOAST_TITLE_ERROR,
};
use crate::models::settings::{SettingKey, SettingsCategory, ThemeMode};
use crate::models::updater::{UpdatePhase, UpdateStatus};
use crate::services::session::resolve_session_file_path;
use crate::services::settings::{resolve_config_dir_path, resolve_settings_file_path};
use crate::state::modal::ActiveModal;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::modals::ModalFrameState;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{modal_shadow, show_borderless_slider, show_editor_scroll_area};
use crate::utils::bytes::format_byte_pair;
use crate::utils::fade::{animate_hover_fade, animate_overlay_fade};
use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Id, Label, Layout, Margin, Order, Popup, Pos2,
    Rect, RichText, ScrollArea, Sense, Slider, Stroke, Vec2,
};

#[derive(Clone, Copy)]
struct TabFadeState {
    displayed: SettingsCategory,
    target: SettingsCategory,
}

pub fn show_settings_modal(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    category: SettingsCategory,
    frame: &ModalFrameState,
    actions: &mut Vec<UiAction>,
) {
    if frame.interactive && frame.esc_pressed {
        state.modal = ActiveModal::None;
        return;
    }

    let tab_state_id = Id::unique("settings_tab_fade_state");
    let tab_fade_id = Id::unique("settings_tab_fade");
    let mut tab_state = if frame.just_opened {
        TabFadeState {
            displayed: category,
            target: category,
        }
    } else {
        ctx.data(|d| d.get_temp::<TabFadeState>(tab_state_id))
            .unwrap_or(TabFadeState {
                displayed: category,
                target: category,
            })
    };
    if tab_state.target != category {
        tab_state.target = category;
    }
    let tab_fade = animate_overlay_fade(ctx, tab_fade_id, tab_state.displayed == tab_state.target);
    if tab_state.displayed != tab_state.target && tab_fade <= 0.0 {
        tab_state.displayed = tab_state.target;
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(tab_state_id, tab_state));
    let displayed_category = tab_state.displayed;
    let content_interactive = frame.interactive && tab_state.displayed == tab_state.target;

    let screen = ctx.content_rect();
    let avail_w = (screen.width() - SPACING_LG * 2.0).max(0.0);
    let avail_h = (screen.height() - SPACING_LG * 2.0).max(0.0);
    let modal_w = avail_w.min(SETTINGS_MODAL_MAX_WIDTH);
    let modal_h = avail_h.min(SETTINGS_MODAL_HEIGHT);

    let mut next_category = category;
    let mut close_clicked = false;

    let card_resp = egui::Area::new(Id::unique("codify_settings_modal"))
        .order(Order::Middle)
        .interactable(frame.interactive)
        .fade_in(false)
        .default_size(Vec2::new(modal_w, modal_h))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_opacity(frame.fade);
            Frame::new()
                .fill(palette().bg_modal)
                .stroke(Stroke::new(STROKE_WIDTH_THIN, palette().bg_divider))
                .shadow(modal_shadow())
                .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
                .inner_margin(Margin::ZERO)
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(modal_w, modal_h));
                    ui.set_max_size(Vec2::new(modal_w, modal_h));

                    let default_spacing = ui.spacing().item_spacing;
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        close_clicked = draw_header(ui, frame.interactive);
                        draw_horizontal_divider(ui);

                        let body_h = (modal_h - SPACING_LG - SPACING_MD - STROKE_WIDTH_THIN).max(0.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(modal_w, body_h),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                draw_nav(ui, category, &mut next_category, body_h, frame.interactive);
                                draw_vertical_divider(ui, body_h);

                                let content_w =
                                    (modal_w - SETTINGS_NAV_WIDTH - DIVIDER_THICKNESS).max(0.0);

                                ui.allocate_ui_with_layout(
                                    Vec2::new(content_w, body_h),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_opacity(frame.fade * tab_fade);
                                        show_editor_scroll_area(
                                            ui,
                                            ScrollArea::vertical()
                                                .id_salt((
                                                    "settings_modal_scroll",
                                                    displayed_category,
                                                ))
                                                .auto_shrink([false, false]),
                                            |ui| {
                                                let inner_w =
                                                    (ui.available_width() - SPACING_MD * 2.0)
                                                        .max(0.0);
                                                Frame::new()
                                                    .inner_margin(Margin::same(SPACING_MD as i8))
                                                    .show(ui, |ui| {
                                                        ui.spacing_mut().item_spacing =
                                                            default_spacing;
                                                        ui.set_width(inner_w);
                                                        match displayed_category {
                                                            SettingsCategory::General => {
                                                                draw_general_section(
                                                                    ui,
                                                                    state,
                                                                    content_interactive,
                                                                    actions,
                                                                );
                                                            }
                                                            SettingsCategory::Editor => {
                                                                draw_editor_section(
                                                                    ui,
                                                                    state,
                                                                    content_interactive,
                                                                );
                                                            }
                                                            SettingsCategory::Appearance => {
                                                                draw_appearance_section(
                                                                    ui,
                                                                    state,
                                                                    content_interactive,
                                                                );
                                                            }
                                                            SettingsCategory::About => {
                                                                draw_about_section(
                                                                    ui,
                                                                    &state.updater.status,
                                                                    state.updater.is_busy
                                                                        || state
                                                                            .updater
                                                                            .restart_at
                                                                            .is_some(),
                                                                    content_interactive,
                                                                    actions,
                                                                );
                                                            }
                                                        }
                                                    });
                                            },
                                        );
                                    },
                                );
                            },
                        );
                    });
                });
        });

    ctx.move_to_top(card_resp.response.layer_id);

    if close_clicked && frame.interactive {
        state.modal = ActiveModal::None;
        return;
    }
    if next_category != category && frame.interactive {
        state.modal = ActiveModal::Settings {
            category: next_category,
        };
    }

    if frame.interactive
        && frame.backdrop_clicked
        && !frame.just_opened
        && !frame.popup_was_open
        && !Popup::is_any_open(ctx)
    {
        state.modal = ActiveModal::None;
    }
}

fn draw_header(ui: &mut egui::Ui, interactive: bool) -> bool {
    let mut close_clicked = false;
    Frame::new()
        .inner_margin(Margin::symmetric(SPACING_MD as i8, SPACING_SM as i8))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), SPACING_LG),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(SETTINGS_TITLE)
                                .strong()
                                .size(FONT_SIZE_MODAL_HEADER)
                                .color(palette().text_bright),
                        )
                        .selectable(false),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let btn_size = Vec2::splat(SPACING_LG);
                        let (rect, resp) = ui.allocate_exact_size(
                            btn_size,
                            if interactive {
                                Sense::click()
                            } else {
                                Sense::empty()
                            },
                        );
                        let hover_fade = animate_hover_fade(
                            ui.ctx(),
                            ui.make_persistent_id("settings_close_hover"),
                            interactive && resp.hovered(),
                        );
                        if hover_fade > 0.0 {
                            ui.painter().rect_filled(
                                rect,
                                CornerRadius::same(CORNER_RADIUS_SM),
                                palette().bg_hover.gamma_multiply(hover_fade),
                            );
                        }
                        let tint = palette()
                            .text_secondary
                            .lerp_to_gamma(palette().text_bright, hover_fade);
                        let icon_rect =
                            Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE_UI));
                        ui_icon_image(UiIcon::Close, ICON_SIZE_UI, tint).paint_at(ui, icon_rect);
                        if resp.on_hover_text(TOOLTIP_CLOSE_SETTINGS).clicked() {
                            close_clicked = true;
                        }
                    });
                },
            );
        });
    close_clicked
}

fn draw_nav(
    ui: &mut egui::Ui,
    active: SettingsCategory,
    next: &mut SettingsCategory,
    height: f32,
    interactive: bool,
) {
    let count = SettingsCategory::ALL.len();
    let item_h = SPACING_LG;
    let total_h = count as f32 * item_h + count.saturating_sub(1) as f32 * SPACING_XS;
    let inner_h = (height - SPACING_SM * 2.0).max(0.0);
    let top_pad = ((inner_h - total_h) * 0.5).max(0.0);

    ui.allocate_ui_with_layout(
        Vec2::new(SETTINGS_NAV_WIDTH, height),
        Layout::top_down(Align::Min),
        |ui| {
            Frame::new()
                .inner_margin(Margin::same(SPACING_SM as i8))
                .show(ui, |ui| {
                    if top_pad > 0.0 {
                        ui.add_space(top_pad);
                    }
                    for (idx, cat) in SettingsCategory::ALL.into_iter().enumerate() {
                        let label = category_label(cat);
                        let is_selected = cat == active;
                        let item_w = (SETTINGS_NAV_WIDTH - SPACING_MD).max(0.0);
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(item_w, item_h),
                            if interactive {
                                Sense::click()
                            } else {
                                Sense::empty()
                            },
                        );
                        let hover_fade = animate_hover_fade(
                            ui.ctx(),
                            ui.make_persistent_id(("settings_nav_hover", label)),
                            interactive && resp.hovered(),
                        );
                        let bg = if is_selected {
                            palette().bg_active_row
                        } else if hover_fade > 0.0 {
                            palette().bg_hover.gamma_multiply(hover_fade)
                        } else {
                            Color32::TRANSPARENT
                        };
                        if bg != Color32::TRANSPARENT {
                            ui.painter()
                                .rect_filled(rect, CornerRadius::same(CORNER_RADIUS_SM), bg);
                        }
                        let text_color = if is_selected {
                            palette().text_bright
                        } else {
                            palette()
                                .text_secondary
                                .lerp_to_gamma(palette().text_bright, hover_fade)
                        };
                        let galley = ui.painter().layout_no_wrap(
                            label.to_owned(),
                            FontId::proportional(FONT_SIZE_UI),
                            text_color,
                        );
                        let text_pos = Pos2::new(
                            rect.left() + SPACING_SM,
                            rect.center().y - galley.size().y * 0.5,
                        );
                        ui.painter().galley(text_pos, galley, text_color);
                        if interactive && resp.clicked() {
                            *next = cat;
                        }
                        if idx + 1 < count {
                            ui.add_space(SPACING_XS);
                        }
                    }
                });
        },
    );
}

fn category_label(cat: SettingsCategory) -> &'static str {
    match cat {
        SettingsCategory::General => SETTINGS_CAT_GENERAL,
        SettingsCategory::Editor => SETTINGS_CAT_EDITOR,
        SettingsCategory::Appearance => SETTINGS_CAT_APPEARANCE,
        SettingsCategory::About => SETTINGS_CAT_ABOUT,
    }
}

struct SettingRowMeta<'a> {
    id_salt: &'a str,
    title: &'a str,
    description: &'a str,
    reset_key: Option<SettingKey>,
    interactive: bool,
}

fn draw_general_section(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    interactive: bool,
    actions: &mut Vec<UiAction>,
) {
    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "general_auto_save",
            title: SETTINGS_AUTO_SAVE_LABEL,
            description: SETTINGS_AUTO_SAVE_DESC,
            reset_key: Some(SettingKey::AutoSave),
            interactive,
        },
        |ui, state| {
            let mut value = state.auto_save;
            if ui.checkbox(&mut value, "").changed() {
                state.auto_save = value;
                state.mark_session_dirty();
            }
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "general_show_welcome",
            title: SETTINGS_SHOW_WELCOME_LABEL,
            description: SETTINGS_SHOW_WELCOME_DESC,
            reset_key: Some(SettingKey::ShowWelcomeOnStartup),
            interactive,
        },
        |ui, state| {
            let mut value = state.show_welcome_on_startup;
            if ui.checkbox(&mut value, "").changed() {
                state.show_welcome_on_startup = value;
                state.mark_session_dirty();
            }
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "general_show_toasts",
            title: SETTINGS_SHOW_TOASTS_LABEL,
            description: SETTINGS_SHOW_TOASTS_DESC,
            reset_key: Some(SettingKey::ShowToasts),
            interactive,
        },
        |ui, state| {
            if ui.checkbox(&mut state.settings.show_toasts, "").changed() {
                if !state.settings.show_toasts {
                    state.toasts.clear();
                }
                state.mark_settings_changed(false);
            }
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "general_recent_folders",
            title: SETTINGS_RECENT_FOLDERS_LABEL,
            description: SETTINGS_RECENT_FOLDERS_DESC,
            reset_key: None,
            interactive,
        },
        |ui, state| {
            let has_recent = !state.recent_folders.is_empty();
            if ui
                .add_enabled(has_recent, egui::Button::new(SETTINGS_CLEAR_RECENT_BUTTON))
                .clicked()
            {
                actions.push(UiAction::ClearRecentFolders);
            }
        },
    );
}

fn draw_editor_section(ui: &mut egui::Ui, state: &mut WorkspaceState, interactive: bool) {
    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "editor_font_size",
            title: SETTINGS_EDITOR_FONT_SIZE_LABEL,
            description: SETTINGS_EDITOR_FONT_SIZE_DESC,
            reset_key: Some(SettingKey::EditorFontSize),
            interactive,
        },
        |ui, state| {
            show_borderless_slider(ui, |ui| {
                ui.add_sized(
                    Vec2::new(SETTINGS_CONTROL_WIDTH, SPACING_MD),
                    Slider::new(
                        &mut state.settings.editor_font_size,
                        FONT_SIZE_EDITOR_MIN..=FONT_SIZE_EDITOR_MAX,
                    )
                    .step_by(FONT_SIZE_EDITOR_STEP as f64)
                    .suffix(UNIT_PX_SUFFIX),
                )
            })
            .changed()
            .then(|| state.mark_settings_changed(true));
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "editor_line_height",
            title: SETTINGS_LINE_HEIGHT_LABEL,
            description: SETTINGS_LINE_HEIGHT_DESC,
            reset_key: Some(SettingKey::LineHeightFactor),
            interactive,
        },
        |ui, state| {
            show_borderless_slider(ui, |ui| {
                ui.add_sized(
                    Vec2::new(SETTINGS_CONTROL_WIDTH, SPACING_MD),
                    Slider::new(
                        &mut state.settings.line_height_factor,
                        LINE_HEIGHT_MIN..=LINE_HEIGHT_MAX,
                    )
                    .step_by(LINE_HEIGHT_STEP as f64),
                )
            })
            .changed()
            .then(|| state.mark_settings_changed(false));
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "editor_tab_size",
            title: SETTINGS_TAB_SIZE_LABEL,
            description: SETTINGS_TAB_SIZE_DESC,
            reset_key: Some(SettingKey::TabSize),
            interactive,
        },
        |ui, state| {
            let current = state.settings.tab_size;
            egui::ComboBox::from_id_salt("settings_tab_size_combo")
                .width(SETTINGS_CONTROL_WIDTH)
                .selected_text(current.to_string())
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut state.settings.tab_size, TAB_SIZE, TAB_SIZE.to_string())
                        .changed()
                    {
                        state.mark_settings_changed(false);
                    }
                    if ui
                        .selectable_value(
                            &mut state.settings.tab_size,
                            TAB_SIZE_LARGE,
                            TAB_SIZE_LARGE.to_string(),
                        )
                        .changed()
                    {
                        state.mark_settings_changed(false);
                    }
                });
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "editor_auto_close",
            title: SETTINGS_AUTO_CLOSE_LABEL,
            description: SETTINGS_AUTO_CLOSE_DESC,
            reset_key: Some(SettingKey::AutoClosePairs),
            interactive,
        },
        |ui, state| {
            if ui.checkbox(&mut state.settings.auto_close_pairs, "").changed() {
                state.mark_settings_changed(false);
            }
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "editor_line_numbers",
            title: SETTINGS_LINE_NUMBERS_LABEL,
            description: SETTINGS_LINE_NUMBERS_DESC,
            reset_key: Some(SettingKey::ShowLineNumbers),
            interactive,
        },
        |ui, state| {
            if ui.checkbox(&mut state.settings.show_line_numbers, "").changed() {
                state.mark_settings_changed(false);
            }
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "editor_word_wrap",
            title: SETTINGS_WORD_WRAP_LABEL,
            description: SETTINGS_WORD_WRAP_DESC,
            reset_key: Some(SettingKey::WordWrap),
            interactive,
        },
        |ui, state| {
            if ui.checkbox(&mut state.settings.word_wrap, "").changed() {
                state.mark_settings_changed(false);
            }
        },
    );
}

fn draw_appearance_section(ui: &mut egui::Ui, state: &mut WorkspaceState, interactive: bool) {
    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "appearance_theme",
            title: SETTINGS_THEME_LABEL,
            description: SETTINGS_THEME_DESC,
            reset_key: Some(SettingKey::Theme),
            interactive,
        },
        |ui, state| {
            let selected_label = match state.settings.theme {
                ThemeMode::Dark => SETTINGS_THEME_DARK,
                ThemeMode::Light => SETTINGS_THEME_LIGHT,
            };
            egui::ComboBox::from_id_salt("settings_theme_combo")
                .width(SETTINGS_CONTROL_WIDTH)
                .selected_text(selected_label)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(
                            &mut state.settings.theme,
                            ThemeMode::Dark,
                            SETTINGS_THEME_DARK,
                        )
                        .changed()
                    {
                        state.mark_settings_changed(true);
                    }
                    if ui
                        .selectable_value(
                            &mut state.settings.theme,
                            ThemeMode::Light,
                            SETTINGS_THEME_LIGHT,
                        )
                        .changed()
                    {
                        state.mark_settings_changed(true);
                    }
                });
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "appearance_ui_font_size",
            title: SETTINGS_UI_FONT_SIZE_LABEL,
            description: SETTINGS_UI_FONT_SIZE_DESC,
            reset_key: Some(SettingKey::UiFontSize),
            interactive,
        },
        |ui, state| {
            show_borderless_slider(ui, |ui| {
                ui.add_sized(
                    Vec2::new(SETTINGS_CONTROL_WIDTH, SPACING_MD),
                    Slider::new(
                        &mut state.settings.ui_font_size,
                        FONT_SIZE_UI_MIN..=FONT_SIZE_UI_MAX,
                    )
                    .step_by(FONT_SIZE_UI_STEP as f64)
                    .suffix(UNIT_PX_SUFFIX),
                )
            })
            .changed()
            .then(|| state.mark_settings_changed(true));
        },
    );

    draw_setting_row(
        ui,
        state,
        SettingRowMeta {
            id_salt: "appearance_sidebar_width",
            title: SETTINGS_SIDEBAR_WIDTH_LABEL,
            description: SETTINGS_SIDEBAR_WIDTH_DESC,
            reset_key: Some(SettingKey::SidebarWidth),
            interactive,
        },
        |ui, state| {
            if ui.button(SETTINGS_RESET_SIDEBAR_BUTTON).clicked() {
                state.reset_setting(SettingKey::SidebarWidth);
            }
        },
    );
}

fn draw_about_section(
    ui: &mut egui::Ui,
    update_status: &UpdateStatus,
    update_busy: bool,
    interactive: bool,
    actions: &mut Vec<UiAction>,
) {
    let app_name = app_display_name();
    let session_path = resolve_session_file_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let settings_path = resolve_settings_file_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let config_dir = resolve_config_dir_path()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    draw_info_row(ui, SETTINGS_ABOUT_APP_NAME_LABEL, &app_name);
    draw_info_row(ui, SETTINGS_ABOUT_VERSION_LABEL, APP_VERSION);
    draw_info_row(ui, SETTINGS_ABOUT_AUTHOR_LABEL, APP_AUTHOR);
    draw_info_row(ui, SETTINGS_ABOUT_SESSION_PATH_LABEL, &session_path);
    draw_info_row(ui, SETTINGS_ABOUT_SETTINGS_PATH_LABEL, &settings_path);

    ui.add_space(SPACING_SM);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                interactive && !update_busy,
                egui::Button::new(SETTINGS_ABOUT_CHECK_UPDATES_BUTTON),
            )
            .clicked()
        {
            actions.push(UiAction::CheckForUpdates);
        }
        if !config_dir.is_empty()
            && ui
                .add_enabled(
                    interactive,
                    egui::Button::new(SETTINGS_ABOUT_OPEN_CONFIG_BUTTON),
                )
                .clicked()
        {
            actions.push(UiAction::RevealInFileManager(config_dir));
        }
    });

    if let Some((text, is_error)) = format_update_status(update_status) {
        ui.add_space(SPACING_SM);
        let color = if is_error {
            palette().error_text
        } else {
            palette().text_secondary
        };
        ui.add(Label::new(RichText::new(text).color(color)).selectable(true).wrap());
    }
}

fn format_update_status(status: &UpdateStatus) -> Option<(String, bool)> {
    match status.phase {
        UpdatePhase::Idle => None,
        UpdatePhase::Checking => Some((UPDATE_STATUS_CHECKING.to_owned(), false)),
        UpdatePhase::UpToDate => Some((UPDATE_STATUS_UP_TO_DATE.to_owned(), false)),
        UpdatePhase::Downloading => {
            let text = if status.bytes_total > 0 {
                format!(
                    "{UPDATE_STATUS_DOWNLOADING_PREFIX} {}",
                    format_byte_pair(status.bytes_downloaded, status.bytes_total)
                )
            } else {
                format!("{UPDATE_STATUS_DOWNLOADING_PREFIX} {}%...", status.percent)
            };
            Some((text, false))
        }
        UpdatePhase::Installing => Some((UPDATE_STATUS_INSTALLING.to_owned(), false)),
        UpdatePhase::ReadyToRestart => Some((
            format!(
                "{UPDATE_STATUS_RESTARTING_PREFIX} {}...",
                status.version.as_deref().unwrap_or_default()
            ),
            false,
        )),
        UpdatePhase::Failed => Some((
            status
                .error
                .as_deref()
                .unwrap_or(UPDATE_TOAST_TITLE_ERROR)
                .to_owned(),
            true,
        )),
    }
}

fn draw_info_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.vertical(|ui| {
        ui.add(
            Label::new(RichText::new(label).strong().color(palette().text_bright))
                .selectable(false),
        );
        ui.add(
            Label::new(RichText::new(value).color(palette().text_secondary))
                .selectable(true)
                .wrap(),
        );
        ui.add_space(SPACING_SM);
    });
}

fn draw_setting_row<F>(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    meta: SettingRowMeta<'_>,
    control: F,
) where
    F: FnOnce(&mut egui::Ui, &mut WorkspaceState),
{
    Frame::new()
        .inner_margin(Margin::symmetric(SPACING_XS as i8, SPACING_SM as i8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let controls_reserve = SETTINGS_CONTROL_WIDTH + SPACING_LG + SPACING_MD;
                let text_w = (ui.available_width() - controls_reserve).max(SETTINGS_CONTROL_WIDTH);
                ui.allocate_ui_with_layout(
                    Vec2::new(text_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.add(
                            Label::new(RichText::new(meta.title).strong().color(palette().text_bright))
                                .selectable(false)
                                .wrap(),
                        );
                        ui.add(
                            Label::new(RichText::new(meta.description).color(palette().text_secondary))
                                .selectable(false)
                                .wrap(),
                        );
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(key) = meta.reset_key {
                        let btn_size = Vec2::splat(SPACING_LG);
                        let (btn_rect, btn_resp) = ui.allocate_exact_size(
                            btn_size,
                            if meta.interactive {
                                Sense::click()
                            } else {
                                Sense::empty()
                            },
                        );
                        let hover_fade = animate_hover_fade(
                            ui.ctx(),
                            ui.make_persistent_id((meta.id_salt, "more_hover")),
                            meta.interactive && btn_resp.hovered(),
                        );
                        if hover_fade > 0.0 {
                            ui.painter().rect_filled(
                                btn_rect,
                                CornerRadius::same(CORNER_RADIUS_SM),
                                palette().bg_hover.gamma_multiply(hover_fade),
                            );
                        }
                        let tint = palette()
                            .text_secondary
                            .lerp_to_gamma(palette().text_bright, hover_fade);
                        let icon_rect = Rect::from_center_size(
                            btn_rect.center(),
                            Vec2::splat(ICON_SIZE_UI),
                        );
                        ui_icon_image(UiIcon::More, ICON_SIZE_UI, tint).paint_at(ui, icon_rect);
                        let btn_resp = if meta.interactive {
                            btn_resp.on_hover_text(TOOLTIP_SETTING_ACTIONS)
                        } else {
                            btn_resp
                        };
                        if meta.interactive {
                            Popup::menu(&btn_resp).show(|ui| {
                                if ui.button(SETTINGS_RESET_SETTING).clicked() {
                                    state.reset_setting(key);
                                    ui.close();
                                }
                            });
                        }
                    } else {
                        ui.add_space(SPACING_LG);
                    }

                    ui.add_space(SPACING_SM);
                    control(ui, state);
                });
            });
        });
    draw_horizontal_divider(ui);
}

fn draw_horizontal_divider(ui: &mut egui::Ui) {
    let width = ui.available_width().max(0.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, STROKE_WIDTH_THIN), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette().bg_divider);
}

fn draw_vertical_divider(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(DIVIDER_THICKNESS, height), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, palette().bg_divider);
}
