use crate::constants::animation::{
    MAX_FRAME_DELTA_SEC, TOAST_DEFAULT_DURATION_SEC, TOAST_SLIDE_DURATION_SEC,
};
use crate::constants::layout::TOAST_MAX_VISIBLE;
use crate::models::toast::{ToastItem, ToastKind};

#[derive(Debug, Default)]
pub struct ToastState {
    next_id: u64,
    items: Vec<ToastItem>,
}

impl ToastState {
    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        description: impl Into<String>,
    ) {
        self.push_with_duration(kind, title, description, TOAST_DEFAULT_DURATION_SEC);
    }

    pub fn push_with_duration(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        description: impl Into<String>,
        duration_sec: f32,
    ) {
        let title = title.into();
        let title = title.trim();
        let description = description.into();
        let description = description.trim();
        if title.is_empty() && description.is_empty() {
            return;
        }
        let duration = duration_sec.max(TOAST_SLIDE_DURATION_SEC);

        if let Some(existing) = self.items.iter_mut().find(|item| {
            !item.dismissing
                && item.kind == kind
                && item.title == title
                && item.description == description
        }) {
            existing.duration_sec = duration;
            existing.remaining_sec = duration;
            return;
        }

        let active_count = self.items.iter().filter(|item| !item.dismissing).count();
        if active_count >= TOAST_MAX_VISIBLE
            && let Some(oldest) = self.items.iter_mut().find(|item| !item.dismissing)
        {
            oldest.dismissing = true;
        }

        self.next_id = self.next_id.wrapping_add(1);
        self.items.push(ToastItem {
            id: self.next_id,
            kind,
            title: title.to_owned(),
            description: description.to_owned(),
            duration_sec: duration,
            remaining_sec: duration,
            slide_progress: 0.0,
            dismissing: false,
            hovered: false,
        });
    }

    pub fn set_hovered(&mut self, id: u64, hovered: bool) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.hovered = hovered;
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn has_active(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn items(&self) -> &[ToastItem] {
        &self.items
    }

    pub fn tick(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, MAX_FRAME_DELTA_SEC);
        let slide_step = dt / TOAST_SLIDE_DURATION_SEC;

        for item in &mut self.items {
            if item.dismissing {
                item.slide_progress = (item.slide_progress - slide_step).max(0.0);
            } else {
                item.slide_progress = (item.slide_progress + slide_step).min(1.0);
                if !item.hovered {
                    item.remaining_sec = (item.remaining_sec - dt).max(0.0);
                    if item.remaining_sec <= 0.0 {
                        item.dismissing = true;
                    }
                }
            }
        }

        self.items
            .retain(|item| !(item.dismissing && item.slide_progress <= 0.001));

        !self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advance(state: &mut ToastState, total_sec: f32) {
        let mut remaining = total_sec;
        while remaining > 0.0 {
            let step = remaining.min(MAX_FRAME_DELTA_SEC);
            state.tick(step);
            remaining -= step;
        }
    }

    #[test]
    fn slides_in_counts_down_and_slides_out() {
        let mut state = ToastState::default();
        state.push_with_duration(ToastKind::Error, "Error", "Boom", 1.0);
        assert!(state.has_active());
        assert_eq!(state.items()[0].slide_progress, 0.0);

        advance(&mut state, TOAST_SLIDE_DURATION_SEC + 0.01);
        assert!((state.items()[0].slide_progress - 1.0).abs() < 0.01);
        assert!(state.items()[0].remaining_sec < 1.0);

        advance(&mut state, 1.0 - TOAST_SLIDE_DURATION_SEC + MAX_FRAME_DELTA_SEC);
        assert_eq!(state.items().len(), 1);
        assert!(state.items()[0].dismissing);

        advance(&mut state, TOAST_SLIDE_DURATION_SEC + MAX_FRAME_DELTA_SEC);
        assert!(state.items().is_empty());
    }

    #[test]
    fn hover_pauses_and_resumes_countdown_from_same_point() {
        let mut state = ToastState::default();
        state.push_with_duration(ToastKind::Error, "Wait", "Paused", 2.0);
        let id = state.items()[0].id;

        advance(&mut state, 0.5);
        let before_hover = state.items()[0].remaining_sec;

        state.set_hovered(id, true);
        advance(&mut state, 1.5);
        assert!((state.items()[0].remaining_sec - before_hover).abs() < 0.0001);
        assert!(!state.items()[0].dismissing);

        state.set_hovered(id, false);
        advance(&mut state, 0.5);
        assert!(state.items()[0].remaining_sec < before_hover - 0.4);
    }

    #[test]
    fn deduplicates_identical_active_toast_by_resetting_timer() {
        let mut state = ToastState::default();
        state.push_with_duration(ToastKind::Error, "Error", "Same", 2.0);
        advance(&mut state, 1.0);
        state.push_with_duration(ToastKind::Error, "Error", "Same", 2.0);
        assert_eq!(state.items().len(), 1);
        assert!((state.items()[0].remaining_sec - 2.0).abs() < 0.001);
    }
}
