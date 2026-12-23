use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_MD, CORNER_RADIUS_SM, DIVIDER_THICKNESS, MENU_MIN_WIDTH, MENU_POPUP_HEIGHT,
    MENU_VIEWPORT_MARGIN, SPACING_LG, SPACING_MD, SPACING_SM, SPACING_XS,
};
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::menu_shadow;
use crate::utils::fade::animate_hover_fade;
use egui::{
    CornerRadius, FontId, Frame, Margin, Pos2, Rect, Response, Sense, Stroke, Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
};

pub struct MenuItemSpec<'a> {
    pub label: &'a str,
    pub shortcut: Option<&'a str>,
    pub enabled: bool,
    pub checked: bool,
    pub has_submenu: bool,
}

impl<'a> MenuItemSpec<'a> {
    pub fn item(label: &'a str) -> Self {
        Self {
            label,
            shortcut: None,
            enabled: true,
            checked: false,
            has_submenu: false,
        }
    }

    pub fn shortcut(mut self, shortcut: &'a str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn submenu(mut self) -> Self {
        self.has_submenu = true;
        self
    }
}

pub fn configure_menu_scroll(ui: &mut egui::Ui) {
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = false;
    scroll.bar_inner_margin = SPACING_XS;
}

pub fn menu_frame() -> Frame {
    Frame::new()
        .fill(palette().bg_menu)
        .stroke(Stroke::NONE)
        .shadow(menu_shadow())
        .corner_radius(CornerRadius::same(CORNER_RADIUS_MD))
        .inner_margin(Margin::symmetric(SPACING_XS as i8, SPACING_XS as i8))
}

pub fn clamp_popup_pos(ctx: &egui::Context, desired: Pos2, size: Vec2) -> Pos2 {
    let screen = ctx.content_rect();
    let max_x = (screen.right() - size.x - MENU_VIEWPORT_MARGIN).max(screen.left() + MENU_VIEWPORT_MARGIN);
    let max_y =
        (screen.bottom() - size.y - MENU_VIEWPORT_MARGIN).max(screen.top() + MENU_VIEWPORT_MARGIN);
    Pos2::new(
        desired.x.clamp(screen.left() + MENU_VIEWPORT_MARGIN, max_x),
        desired.y.clamp(screen.top() + MENU_VIEWPORT_MARGIN, max_y),
    )
}

pub fn popup_max_content_height(ctx: &egui::Context, top_y: f32) -> f32 {
    let screen = ctx.content_rect();
    (screen.bottom() - top_y - MENU_VIEWPORT_MARGIN - SPACING_XS * 2.0).max(SPACING_LG)
}

pub fn dropdown_bounds_below(
    ctx: &egui::Context,
    desired: Pos2,
    width: f32,
) -> (Pos2, Rect, f32) {
    let screen = ctx.content_rect();
    let left = screen.left() + MENU_VIEWPORT_MARGIN;
    let right = (screen.right() - MENU_VIEWPORT_MARGIN).max(left);
    let max_x = (screen.right() - width - MENU_VIEWPORT_MARGIN).max(left);
    let x = desired.x.clamp(left, max_x);
    let y = desired.y.max(screen.top() + MENU_VIEWPORT_MARGIN);
    let bottom = (screen.bottom() - MENU_VIEWPORT_MARGIN).max(y + SPACING_LG + SPACING_XS * 2.0);
    let constrain = Rect::from_min_max(Pos2::new(left, y), Pos2::new(right, bottom));
    let max_content_height = popup_max_content_height(ctx, y);
    (Pos2::new(x, y), constrain, max_content_height)
}

pub fn draw_menu_separator(ui: &mut egui::Ui) {
    ui.add_space(SPACING_XS);
    let width = ui.available_width().max(MENU_MIN_WIDTH);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, DIVIDER_THICKNESS), Sense::hover());
    let line_rect = rect.shrink2(Vec2::new(SPACING_SM, 0.0));
    ui.painter().rect_filled(line_rect, 0.0, palette().bg_divider);
    ui.add_space(SPACING_XS);
}

pub fn draw_menu_item(ui: &mut egui::Ui, spec: MenuItemSpec<'_>, id_salt: &str) -> Response {
    let width = MENU_MIN_WIDTH;
    let font = FontId::proportional(FONT_SIZE_UI);
    let label_color = if spec.enabled {
        palette().text_primary
    } else {
        palette().text_muted
    };
    let hint_color = palette().text_muted;

    let hint_galley = if !spec.has_submenu {
        spec.shortcut
            .map(|s| ui.painter().layout_no_wrap(s.to_owned(), font.clone(), hint_color))
    } else {
        None
    };

    let reserved_right = if spec.has_submenu {
        ICON_SIZE_UI + SPACING_SM
    } else if let Some(ref hg) = hint_galley {
        hg.size().x + SPACING_MD
    } else {
        SPACING_SM
    };

    let text_left_offset = SPACING_XS + ICON_SIZE_UI + SPACING_XS;
    let max_label_width = (width - text_left_offset - reserved_right).max(ICON_SIZE_UI);
    let mut job = LayoutJob::single_section(
        spec.label.to_owned(),
        TextFormat::simple(font.clone(), label_color),
    );
    job.wrap = TextWrapping {
        max_width: max_label_width,
        max_rows: 1,
        break_anywhere: true,
        ..TextWrapping::default()
    };
    let label_galley = ui.painter().layout_job(job);
    let height = SPACING_LG;
    let sense = if spec.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);

    let hover_alpha = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(id_salt),
        spec.enabled && response.hovered(),
    );
    if hover_alpha > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_hover.gamma_multiply(hover_alpha),
        );
    }

    let check_area_left = rect.left() + SPACING_XS;
    if spec.checked {
        let icon_rect = Rect::from_center_size(
            Pos2::new(check_area_left + ICON_SIZE_UI * 0.5, rect.center().y),
            Vec2::splat(ICON_SIZE_UI),
        );
        ui_icon_image(UiIcon::Check, ICON_SIZE_UI, palette().text_primary).paint_at(ui, icon_rect);
    }

    let text_left = check_area_left + ICON_SIZE_UI + SPACING_XS;
    let label_pos = Pos2::new(text_left, rect.center().y - label_galley.size().y * 0.5);
    ui.painter().galley(label_pos, label_galley, label_color);

    let right_edge = rect.right() - SPACING_SM;
    if spec.has_submenu {
        let chevron_rect = Rect::from_center_size(
            Pos2::new(right_edge - ICON_SIZE_UI * 0.5, rect.center().y),
            Vec2::splat(ICON_SIZE_UI),
        );
        ui_icon_image(UiIcon::ChevronRight, ICON_SIZE_UI, palette().text_secondary)
            .paint_at(ui, chevron_rect);
    } else if let Some(hg) = hint_galley {
        let hint_pos = Pos2::new(
            right_edge - hg.size().x,
            rect.center().y - hg.size().y * 0.5,
        );
        ui.painter().galley(hint_pos, hg, hint_color);
    }

    response
}

pub fn clamped_popup_pos_with_memory(
    ctx: &egui::Context,
    size_id: egui::Id,
    desired: Pos2,
) -> Pos2 {
    let last_size = ctx
        .data(|d| d.get_temp::<Vec2>(size_id))
        .unwrap_or_else(|| Vec2::new(MENU_MIN_WIDTH, MENU_POPUP_HEIGHT));
    clamp_popup_pos(ctx, desired, last_size)
}

pub fn should_dismiss_popup(ctx: &egui::Context, area_rect: Rect) -> bool {
    let esc_pressed = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    let clicked_outside = ctx.input(|input| {
        if !input.pointer.any_pressed() {
            return false;
        }
        let Some(pos) = input.pointer.interact_pos() else {
            return true;
        };
        !area_rect.contains(pos)
    });
    esc_pressed || clicked_outside
}
