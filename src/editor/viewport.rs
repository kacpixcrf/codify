use crate::utils::smooth_scroll::smooth_step_scroll;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct SmoothScroll2D {
    pub current_x: f32,
    pub current_y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub last_activity: Option<Instant>,
}

impl SmoothScroll2D {
    pub fn touch_activity(&mut self) {
        self.last_activity = Some(Instant::now());
    }

    pub fn clamp_targets(&mut self, max_x: f32, max_y: f32) {
        self.target_x = self.target_x.clamp(0.0, max_x.max(0.0));
        self.target_y = self.target_y.clamp(0.0, max_y.max(0.0));
        self.current_x = self.current_x.clamp(0.0, max_x.max(0.0));
        self.current_y = self.current_y.clamp(0.0, max_y.max(0.0));
    }

    pub fn add_wheel_delta(&mut self, delta_x: f32, delta_y: f32, max_x: f32, max_y: f32) {
        self.target_x = (self.target_x - delta_x).clamp(0.0, max_x.max(0.0));
        self.target_y = (self.target_y - delta_y).clamp(0.0, max_y.max(0.0));
        if delta_x != 0.0 || delta_y != 0.0 {
            self.touch_activity();
        }
    }

    pub fn set_immediate(&mut self, x: f32, y: f32, max_x: f32, max_y: f32) {
        self.target_x = x.clamp(0.0, max_x.max(0.0));
        self.target_y = y.clamp(0.0, max_y.max(0.0));
        self.current_x = self.target_x;
        self.current_y = self.target_y;
        self.touch_activity();
    }

    pub fn step(&mut self, dt_sec: f32) -> bool {
        let (next_x, moving_x) = smooth_step_scroll(self.current_x, self.target_x, dt_sec);
        let (next_y, moving_y) = smooth_step_scroll(self.current_y, self.target_y, dt_sec);
        self.current_x = next_x;
        self.current_y = next_y;
        let moving = moving_x || moving_y;
        if moving {
            self.touch_activity();
        }
        moving
    }
}
