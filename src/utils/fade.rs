use crate::constants::animation::{FADE_DURATION_SEC, IDLE_REPAINT_MIN_SEC, SCROLLBAR_IDLE_SEC};
use egui::Id;
use std::time::{Duration, Instant};

pub fn animate_overlay_fade(ctx: &egui::Context, id: Id, is_open: bool) -> f32 {
    ctx.animate_bool_with_time(id, is_open, FADE_DURATION_SEC)
}

pub fn animate_hover_fade(ctx: &egui::Context, id: Id, is_active: bool) -> f32 {
    ctx.animate_bool_with_time(id, is_active, FADE_DURATION_SEC)
}

pub fn resolve_overlay_snapshot<T: Clone + Send + Sync + 'static>(
    ctx: &egui::Context,
    snapshot_id: Id,
    active: Option<&T>,
    fade: f32,
) -> Option<T> {
    if let Some(current) = active {
        ctx.data_mut(|data| data.insert_temp(snapshot_id, current.clone()));
        return Some(current.clone());
    }
    if fade > 0.0 {
        return ctx.data_mut(|data| data.get_temp::<T>(snapshot_id));
    }
    ctx.data_mut(|data| data.remove::<T>(snapshot_id));
    None
}

pub fn idle_fade_opacity(
    ctx: &egui::Context,
    id: Id,
    last_activity: Option<Instant>,
    active_override: bool,
) -> f32 {
    let target_visible = if active_override {
        true
    } else if let Some(last) = last_activity {
        let elapsed = last.elapsed().as_secs_f32();
        if elapsed < SCROLLBAR_IDLE_SEC {
            let remaining = (SCROLLBAR_IDLE_SEC - elapsed).max(IDLE_REPAINT_MIN_SEC);
            ctx.request_repaint_after(Duration::from_secs_f32(remaining));
            true
        } else {
            false
        }
    } else {
        false
    };
    ctx.animate_bool_with_time(id, target_visible, FADE_DURATION_SEC)
}
