use crate::constants::animation::EXPLORER_MARQUEE_FILL_OPACITY;
use crate::constants::layout::STROKE_WIDTH_THIN;
use crate::ui::theme::colors::palette;
use egui::{CornerRadius, Id, Pos2, Rect, Stroke, StrokeKind};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct MarqueeSelectionState {
    pub origin: Pos2,
    pub current: Pos2,
    pub base_selection: Vec<String>,
    pub additive: bool,
}

impl MarqueeSelectionState {
    pub fn rect(&self) -> Rect {
        Rect::from_two_pos(self.origin, self.current)
    }
}

pub fn marquee_state_id() -> Id {
    Id::unique("codify_explorer_marquee")
}

pub fn compute_marquee_selection(
    state: &MarqueeSelectionState,
    row_rects: &[(String, Rect)],
) -> Vec<String> {
    let selection_rect = state.rect();
    let mut selected = if state.additive {
        state.base_selection.clone()
    } else {
        Vec::new()
    };
    for (path, row_rect) in row_rects {
        if row_rect.intersects(selection_rect)
            && !selected.iter().any(|existing| existing == path)
        {
            selected.push(path.clone());
        }
    }
    selected
}

pub fn selection_matches(
    selected_paths: &BTreeSet<String>,
    primary_path: Option<&str>,
    next_paths: &[String],
) -> bool {
    if next_paths.is_empty() {
        return selected_paths.is_empty() && primary_path.is_none();
    }
    selected_paths.len() == next_paths.len()
        && next_paths.iter().all(|path| selected_paths.contains(path))
}

pub fn paint_marquee_rect(ui: &egui::Ui, rect: Rect) {
    let painter = ui.painter().with_clip_rect(ui.clip_rect());
    painter.rect_filled(
        rect,
        CornerRadius::ZERO,
        palette()
            .editor_selection
            .gamma_multiply(EXPLORER_MARQUEE_FILL_OPACITY),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(STROKE_WIDTH_THIN, palette().text_accent),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Vec2;

    fn sample_rows() -> Vec<(String, Rect)> {
        vec![
            (
                "/root/a.rs".to_owned(),
                Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 20.0)),
            ),
            (
                "/root/b.rs".to_owned(),
                Rect::from_min_size(Pos2::new(0.0, 20.0), Vec2::new(200.0, 20.0)),
            ),
            (
                "/root/c.rs".to_owned(),
                Rect::from_min_size(Pos2::new(0.0, 40.0), Vec2::new(200.0, 20.0)),
            ),
        ]
    }

    #[test]
    fn compute_marquee_selection_replaces_or_unions_base_selection() {
        let rows = sample_rows();
        let replace = MarqueeSelectionState {
            origin: Pos2::new(150.0, 50.0),
            current: Pos2::new(100.0, 25.0),
            base_selection: vec!["/root/a.rs".to_owned()],
            additive: false,
        };
        assert_eq!(
            compute_marquee_selection(&replace, &rows),
            vec!["/root/b.rs", "/root/c.rs"]
        );

        let additive = MarqueeSelectionState {
            additive: true,
            ..replace
        };
        assert_eq!(
            compute_marquee_selection(&additive, &rows),
            vec!["/root/a.rs", "/root/b.rs", "/root/c.rs"]
        );
    }

    #[test]
    fn selection_matches_checks_primary_and_set() {
        let empty = BTreeSet::new();
        assert!(selection_matches(&empty, None, &[]));
        assert!(!selection_matches(&empty, Some("/root/a.rs"), &[]));

        let set: BTreeSet<String> = ["/root/a.rs".to_owned(), "/root/b.rs".to_owned()]
            .into_iter()
            .collect();
        assert!(selection_matches(
            &set,
            Some("/root/b.rs"),
            &["/root/b.rs".to_owned(), "/root/a.rs".to_owned()]
        ));
        assert!(!selection_matches(
            &set,
            Some("/root/a.rs"),
            &["/root/a.rs".to_owned()]
        ));
    }
}
