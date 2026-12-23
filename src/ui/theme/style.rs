use crate::constants::animation::{
    SCROLLBAR_ACTIVE_ALPHA, SCROLLBAR_DORMANT_ALPHA, SCROLLBAR_INTERACT_ALPHA, TOOLTIP_DELAY_SEC,
};
use crate::constants::editor::{FONT_SIZE_H2, FONT_SIZE_SMALL, FONT_SIZE_TITLE};
use crate::constants::layout::{
    CORNER_RADIUS_LG, CORNER_RADIUS_NONE, CORNER_RADIUS_SM, DIVIDER_THICKNESS,
    SCROLLBAR_HANDLE_MIN_LENGTH, SCROLLBAR_MARGIN, SCROLLBAR_WIDTH, SHADOW_MENU_BLUR,
    SHADOW_MENU_OFFSET_Y, SHADOW_MODAL_BLUR, SHADOW_MODAL_OFFSET_Y, SPACING_SM, SPACING_XS,
    STROKE_WIDTH_THIN,
};
use crate::models::settings::ThemeMode;
use crate::ui::theme::colors::{palette, set_theme_mode};
use egui::style::{ScrollStyle, Selection, WidgetVisuals, Widgets};
use egui::{
    CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, Style,
    TextStyle, Theme, Vec2, Visuals,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

const SANS_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/TTF/Inter-Regular.ttf",
    "/usr/share/fonts/inter/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "C:\\Windows\\Fonts\\segoeui.ttf",
];

const SANS_BOLD_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/TTF/Inter-Bold.ttf",
    "/usr/share/fonts/inter/Inter-Bold.ttf",
    "/usr/share/fonts/truetype/inter/Inter-Bold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "C:\\Windows\\Fonts\\segoeuib.ttf",
];

const BOLD_FONT_FAMILY: &str = "codify-bold";

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD_FONT_FAMILY.into()))
}

const MONO_FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf",
    "/usr/share/fonts/TTF/FiraCode-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/System/Library/Fonts/SFNSMono.ttf",
    "C:\\Windows\\Fonts\\consola.ttf",
];

fn load_first_available_font(candidates: &[&str]) -> Option<FontData> {
    for candidate in candidates {
        let path = Path::new(candidate);
        if path.is_file()
            && let Ok(bytes) = fs::read(path)
        {
            return Some(FontData::from_owned(bytes));
        }
    }
    None
}

pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    if let Some(sans_data) = load_first_available_font(SANS_FONT_CANDIDATES) {
        let name = "codify-sans".to_owned();
        fonts.font_data.insert(name.clone(), Arc::new(sans_data));
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, name);
        }
    }

    if let Some(mono_data) = load_first_available_font(MONO_FONT_CANDIDATES) {
        let name = "codify-mono".to_owned();
        fonts.font_data.insert(name.clone(), Arc::new(mono_data));
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, name);
        }
    }

    let mut bold_chain = Vec::new();
    if let Some(bold_data) = load_first_available_font(SANS_BOLD_FONT_CANDIDATES) {
        let name = "codify-sans-bold".to_owned();
        fonts.font_data.insert(name.clone(), Arc::new(bold_data));
        bold_chain.push(name);
    }
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        bold_chain.extend(prop.iter().cloned());
    }
    fonts
        .families
        .insert(FontFamily::Name(BOLD_FONT_FAMILY.into()), bold_chain);

    ctx.set_fonts(fonts);
}

fn build_widget_visuals(
    bg_fill: egui::Color32,
    weak_bg_fill: egui::Color32,
    fg_color: egui::Color32,
) -> WidgetVisuals {
    let radius = CornerRadius::same(CORNER_RADIUS_SM);
    WidgetVisuals {
        bg_fill,
        weak_bg_fill,
        bg_stroke: Stroke::NONE,
        corner_radius: radius,
        fg_stroke: Stroke::new(STROKE_WIDTH_THIN, fg_color),
        expansion: 0.0,
    }
}

pub fn menu_shadow() -> Shadow {
    Shadow {
        offset: [0, SHADOW_MENU_OFFSET_Y],
        blur: SHADOW_MENU_BLUR,
        spread: 0,
        color: palette().shadow_menu_color,
    }
}

pub fn modal_shadow() -> Shadow {
    Shadow {
        offset: [0, SHADOW_MODAL_OFFSET_Y],
        blur: SHADOW_MODAL_BLUR,
        spread: 0,
        color: palette().shadow_modal_color,
    }
}

pub fn window_corner_radius(is_maximized: bool) -> u8 {
    if is_maximized {
        CORNER_RADIUS_NONE
    } else {
        CORNER_RADIUS_LG
    }
}

pub fn show_borderless_slider<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let widgets = &mut ui.style_mut().visuals.widgets;
    let inactive_w = widgets.inactive.fg_stroke.width;
    let hovered_w = widgets.hovered.fg_stroke.width;
    let active_w = widgets.active.fg_stroke.width;
    widgets.inactive.fg_stroke.width = 0.0;
    widgets.hovered.fg_stroke.width = 0.0;
    widgets.active.fg_stroke.width = 0.0;
    let result = add_contents(ui);
    let widgets = &mut ui.style_mut().visuals.widgets;
    widgets.inactive.fg_stroke.width = inactive_w;
    widgets.hovered.fg_stroke.width = hovered_w;
    widgets.active.fg_stroke.width = active_w;
    result
}

pub fn show_editor_scroll_area<R>(
    ui: &mut egui::Ui,
    scroll_area: egui::ScrollArea,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let saved_style = ui.style().clone();
    let p = palette();
    let radius = CornerRadius::same(CORNER_RADIUS_SM);
    let style = ui.style_mut();
    style.visuals.extreme_bg_color = egui::Color32::TRANSPARENT;
    style.visuals.widgets.inactive.fg_stroke.color = p.scrollbar_thumb;
    style.visuals.widgets.hovered.fg_stroke.color = p.scrollbar_thumb_hover;
    style.visuals.widgets.active.fg_stroke.color = p.scrollbar_thumb_hover;
    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.widgets.hovered.corner_radius = radius;
    style.visuals.widgets.active.corner_radius = radius;
    style.spacing.scroll.foreground_color = true;
    style.spacing.scroll.dormant_background_opacity = 0.0;
    style.spacing.scroll.active_background_opacity = 0.0;
    style.spacing.scroll.interact_background_opacity = 0.0;
    style.spacing.scroll.dormant_handle_opacity = 1.0;
    style.spacing.scroll.active_handle_opacity = 1.0;
    style.spacing.scroll.interact_handle_opacity = 1.0;
    let output = scroll_area.show(ui, |ui| {
        ui.set_style(saved_style.clone());
        add_contents(ui)
    });
    ui.set_style(saved_style);
    output
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode, ui_font_size: f32, editor_font_size: f32) {
    set_theme_mode(mode);
    let p = palette();
    let is_light = mode == ThemeMode::Light;
    let mut visuals = if is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    visuals.dark_mode = !is_light;
    visuals.override_text_color = Some(p.text_primary);
    visuals.panel_fill = p.bg_app;
    visuals.window_fill = p.bg_editor;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_hover;
    visuals.text_edit_bg_color = Some(p.bg_input);
    visuals.code.bg_color = p.bg_input_focus;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = CornerRadius::same(CORNER_RADIUS_SM);
    visuals.menu_corner_radius = CornerRadius::same(CORNER_RADIUS_SM);
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.selection = Selection {
        bg_fill: p.editor_selection,
        stroke: Stroke::new(STROKE_WIDTH_THIN, p.text_bright),
    };
    visuals.widgets = Widgets {
        noninteractive: build_widget_visuals(p.bg_app, p.bg_app, p.text_primary),
        inactive: build_widget_visuals(
            p.bg_button_secondary,
            p.bg_button_secondary,
            p.text_primary,
        ),
        hovered: build_widget_visuals(
            p.bg_button_secondary_hover,
            p.bg_button_secondary_hover,
            p.text_bright,
        ),
        active: build_widget_visuals(p.bg_hover, p.bg_hover, p.text_bright),
        open: build_widget_visuals(p.bg_hover, p.bg_hover, p.text_bright),
    };
    visuals.hyperlink_color = p.text_accent;

    let mut text_styles = BTreeMap::new();
    text_styles.insert(
        TextStyle::Small,
        FontId::new(FONT_SIZE_SMALL, FontFamily::Proportional),
    );
    text_styles.insert(
        TextStyle::Body,
        FontId::new(ui_font_size, FontFamily::Proportional),
    );
    text_styles.insert(
        TextStyle::Button,
        FontId::new(ui_font_size, FontFamily::Proportional),
    );
    text_styles.insert(
        TextStyle::Heading,
        FontId::new(FONT_SIZE_H2, FontFamily::Proportional),
    );
    text_styles.insert(
        TextStyle::Monospace,
        FontId::new(editor_font_size, FontFamily::Monospace),
    );
    text_styles.insert(
        TextStyle::Name("Title".into()),
        FontId::new(FONT_SIZE_TITLE, FontFamily::Proportional),
    );

    let scroll = ScrollStyle {
        floating: true,
        bar_width: SCROLLBAR_WIDTH,
        handle_min_length: SCROLLBAR_HANDLE_MIN_LENGTH,
        bar_inner_margin: SCROLLBAR_MARGIN,
        bar_outer_margin: SCROLLBAR_MARGIN,
        floating_width: SCROLLBAR_WIDTH,
        floating_allocated_width: 0.0,
        foreground_color: false,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: SCROLLBAR_DORMANT_ALPHA,
        active_handle_opacity: SCROLLBAR_ACTIVE_ALPHA,
        interact_handle_opacity: SCROLLBAR_INTERACT_ALPHA,
        ..ScrollStyle::default()
    };

    let mut style = Style {
        visuals,
        text_styles,
        ..Style::default()
    };
    style.spacing.item_spacing = Vec2::new(SPACING_SM, SPACING_XS);
    style.spacing.window_margin = Margin::same(SPACING_SM as i8);
    style.spacing.button_padding = Vec2::new(SPACING_SM, SPACING_XS);
    style.spacing.menu_margin = Margin::same(SPACING_XS as i8);
    style.spacing.indent = SPACING_SM;
    style.spacing.scroll = scroll;
    style.interaction.tooltip_delay = TOOLTIP_DELAY_SEC;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(STROKE_WIDTH_THIN, p.text_secondary);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(DIVIDER_THICKNESS, p.bg_divider);

    let egui_theme = if is_light { Theme::Light } else { Theme::Dark };
    ctx.set_theme(egui_theme);
    ctx.set_style_of(egui_theme, style);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::editor::FONT_SIZE_UI;
    use crate::constants::layout::{WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH};
    use egui::{Color32, Pos2, RawInput, Rect, ScrollArea, Shape};

    fn assert_editor_scrollbar_style(floating: bool) {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);
        apply_theme(&ctx, ThemeMode::Dark, FONT_SIZE_UI, FONT_SIZE_UI);

        let expected_thumb = palette().scrollbar_thumb;
        let expected_fg = palette().text_primary;
        let expected_extreme_bg = palette().bg_input;
        let mut inner_fg = Color32::TRANSPARENT;
        let mut inner_extreme_bg = Color32::TRANSPARENT;
        let mut outer_fg = Color32::TRANSPARENT;
        let mut outer_extreme_bg = Color32::TRANSPARENT;
        let mut last_shapes = Vec::new();

        for frame in 0..4 {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT),
                )),
                time: Some(frame as f64 / 64.0),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                ui.spacing_mut().scroll.floating = floating;
                show_editor_scroll_area(
                    ui,
                    ScrollArea::vertical()
                        .id_salt(("test_scroll", floating))
                        .max_height(128.0)
                        .auto_shrink([false, false]),
                    |ui| {
                        inner_fg = ui.visuals().widgets.inactive.fg_stroke.color;
                        inner_extreme_bg = ui.visuals().extreme_bg_color;
                        ui.allocate_exact_size(Vec2::new(128.0, 512.0), egui::Sense::hover());
                    },
                );
                outer_fg = ui.visuals().widgets.inactive.fg_stroke.color;
                outer_extreme_bg = ui.visuals().extreme_bg_color;
            });
            last_shapes = out.shapes;
            out.textures_delta.clear();
        }

        let mut saw_thumb = false;
        let mut saw_opaque_track = false;
        for clipped in &last_shapes {
            if let Shape::Rect(rect_shape) = &clipped.shape
                && rect_shape.rect.width() <= SCROLLBAR_WIDTH + 2.0
            {
                if rect_shape.rect.height() >= 120.0 && rect_shape.fill.a() > 0 {
                    saw_opaque_track = true;
                }
                if rect_shape.fill == expected_thumb
                    && rect_shape.corner_radius == CornerRadius::same(CORNER_RADIUS_SM)
                {
                    saw_thumb = true;
                }
            }
        }

        assert!(saw_thumb);
        assert!(!saw_opaque_track);
        assert_eq!(inner_fg, expected_fg);
        assert_eq!(inner_extreme_bg, expected_extreme_bg);
        assert_eq!(outer_fg, expected_fg);
        assert_eq!(outer_extreme_bg, expected_extreme_bg);
    }

    #[test]
    fn editor_scroll_area_styles_fixed_and_floating_scrollbars() {
        assert_editor_scrollbar_style(false);
        assert_editor_scrollbar_style(true);
    }
}
