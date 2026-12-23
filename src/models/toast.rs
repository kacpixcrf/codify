#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Error,
    Success,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToastItem {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub description: String,
    pub duration_sec: f32,
    pub remaining_sec: f32,
    pub slide_progress: f32,
    pub dismissing: bool,
    pub hovered: bool,
}

impl ToastItem {
    pub fn progress_ratio(&self) -> f32 {
        if self.duration_sec <= 0.0 {
            return 0.0;
        }
        (self.remaining_sec / self.duration_sec).clamp(0.0, 1.0)
    }
}
