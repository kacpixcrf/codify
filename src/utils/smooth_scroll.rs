use crate::constants::animation::{
    MAX_FRAME_DELTA_SEC, SCROLL_DAMPING_RATE, SCROLL_STOP_THRESHOLD,
};

pub fn smooth_step_scroll(current: f32, target: f32, dt: f32) -> (f32, bool) {
    let delta = target - current;
    if delta.abs() <= SCROLL_STOP_THRESHOLD {
        return (target, false);
    }
    let clamped_dt = dt.clamp(0.0, MAX_FRAME_DELTA_SEC);
    let factor = 1.0 - (-SCROLL_DAMPING_RATE * clamped_dt).exp();
    let next = current + delta * factor;
    if (target - next).abs() <= SCROLL_STOP_THRESHOLD {
        (target, false)
    } else {
        (next, true)
    }
}
