use crate::constants::animation::EXPLORER_CUT_OPACITY;
use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::icons::{ICON_SIZE_FILE, ICON_SIZE_UI};
use crate::constants::layout::{
    CORNER_RADIUS_NONE, CORNER_RADIUS_SM, SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN,
    TREE_BASE_INDENT, TREE_DEPTH_INDENT,
};
use crate::models::explorer::FlattenedTreeRow;
use crate::ui::icons::files::file_icon_image;
use crate::ui::icons::ui::{UiIcon, ui_icon_image_rotated};
use crate::ui::theme::colors::palette;
use crate::utils::fade::animate_hover_fade;
use crate::utils::file_language::detect_file_icon_kind;
use egui::{
    CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2,
    text::{LayoutJob, TextFormat, TextWrapping},
};
use std::f32::consts::FRAC_PI_2;

pub struct TreeRowVisualState {
    pub is_selected: bool,
    pub prev_selected: bool,
    pub next_selected: bool,
    pub is_cut: bool,
    pub is_drop_target: bool,
}

pub struct TreeRowResponse {
    pub response: Response,
    pub content_rect: Rect,
}

pub fn show_tree_row(
    ui: &mut egui::Ui,
    row: &FlattenedTreeRow,
    state: TreeRowVisualState,
) -> TreeRowResponse {
    let row_height = ICON_SIZE_FILE + SPACING_XS;
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, row_height), Sense::click_and_drag());

    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(("tree_row_hover", &row.path)),
        response.hovered() && !state.is_selected && !state.is_drop_target,
    );
    if state.is_drop_target {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_active_row,
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            Stroke::new(STROKE_WIDTH_THIN, palette().text_accent),
            StrokeKind::Inside,
        );
    } else if state.is_selected {
        let top = if state.prev_selected {
            CORNER_RADIUS_NONE
        } else {
            CORNER_RADIUS_SM
        };
        let bottom = if state.next_selected {
            CORNER_RADIUS_NONE
        } else {
            CORNER_RADIUS_SM
        };
        let radius = CornerRadius {
            nw: top,
            ne: top,
            sw: bottom,
            se: bottom,
        };
        ui.painter()
            .rect_filled(rect, radius, palette().bg_active_row);
    } else if hover_fade > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_hover.gamma_multiply(hover_fade),
        );
    }

    let indent = TREE_BASE_INDENT + (row.depth as f32) * TREE_DEPTH_INDENT;
    let mut x = rect.left() + indent;

    let content_right = ui.scope(|ui| {
        if state.is_cut {
            ui.set_opacity(EXPLORER_CUT_OPACITY);
        }

        if row.is_dir {
            let expand_t = animate_hover_fade(
                ui.ctx(),
                ui.make_persistent_id(("tree_row_expand", &row.path)),
                row.is_expanded,
            );
            let chevron_rect = Rect::from_center_size(
                Pos2::new(x + ICON_SIZE_UI * 0.5, rect.center().y),
                Vec2::splat(ICON_SIZE_UI),
            );
            ui_icon_image_rotated(
                UiIcon::ChevronRight,
                ICON_SIZE_UI,
                palette().text_secondary,
                expand_t * FRAC_PI_2,
            )
            .paint_at(ui, chevron_rect);
            x += ICON_SIZE_UI + SPACING_XS;
        } else {
            x += SPACING_SM;
            let icon_kind = detect_file_icon_kind(&row.name);
            let file_rect = Rect::from_center_size(
                Pos2::new(x + ICON_SIZE_FILE * 0.5, rect.center().y),
                Vec2::splat(ICON_SIZE_FILE),
            );
            file_icon_image(icon_kind, ICON_SIZE_FILE).paint_at(ui, file_rect);
            x += ICON_SIZE_FILE + SPACING_XS;
        }

        let text_color = if state.is_selected || state.is_drop_target {
            palette().text_bright
        } else {
            palette().text_primary
        };
        let max_text_w = (rect.right() - SPACING_XS - x).max(0.0);
        let mut content_right = x.min(rect.right());
        if max_text_w > SPACING_XS {
            let mut job = LayoutJob::single_section(
                row.name.clone(),
                TextFormat::simple(FontId::proportional(FONT_SIZE_UI), text_color),
            );
            job.wrap = TextWrapping {
                max_width: max_text_w,
                max_rows: 1,
                break_anywhere: true,
                ..TextWrapping::default()
            };
            let galley = ui.painter().layout_job(job);
            content_right = (x + galley.size().x + SPACING_SM).min(rect.right());
            let text_pos = Pos2::new(x, rect.center().y - galley.size().y * 0.5);
            ui.painter().galley(text_pos, galley, text_color);
        }
        content_right
    });

    let content_rect = Rect::from_min_max(rect.min, Pos2::new(content_right.inner, rect.bottom()));
    TreeRowResponse {
        response,
        content_rect,
    }
}
