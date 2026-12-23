use crate::constants::editor::{SCROLL_WHEEL_LINE_PX, SCROLL_WHEEL_PAGE_PX};
use egui::{Event, MouseWheelUnit, Vec2};

pub fn read_mouse_wheel_delta(ui: &egui::Ui) -> Vec2 {
    ui.input(|input| {
        let mut total = Vec2::ZERO;
        for event in &input.events {
            if let Event::MouseWheel { unit, delta, .. } = event {
                let scaled = match unit {
                    MouseWheelUnit::Point => *delta,
                    MouseWheelUnit::Line => *delta * SCROLL_WHEEL_LINE_PX,
                    MouseWheelUnit::Page => *delta * SCROLL_WHEEL_PAGE_PX,
                };
                total += scaled;
            }
        }
        total
    })
}
