use crate::constants::layout::{SPACING_SM, SPACING_XS};
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use egui::{Area, CursorIcon, Id, Order, PointerButton, Pos2, Rect, ResizeDirection, Sense};

struct ResizeZone {
    id: &'static str,
    rect: Rect,
    direction: ResizeDirection,
    cursor: CursorIcon,
}

pub fn show_window_resizer(
    ctx: &egui::Context,
    state: &WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    if state.is_maximized
        || state.modal.is_open()
        || state.menus.is_any_open()
        || state.is_dragging_sidebar
    {
        return;
    }

    let screen = ctx.content_rect();
    let zones = build_resize_zones(screen, SPACING_XS, SPACING_SM);
    let primary_pressed = ctx.input(|input| input.pointer.button_pressed(PointerButton::Primary));
    let hover_pos = ctx.input(|input| input.pointer.hover_pos());
    let pointer_idle = ctx.dragged_id().is_none();

    for zone in zones {
        if zone.rect.width() <= 0.0 || zone.rect.height() <= 0.0 {
            continue;
        }
        Area::new(Id::unique(zone.id))
            .order(Order::Foreground)
            .interactable(true)
            .constrain(false)
            .fade_in(false)
            .fixed_pos(zone.rect.min)
            .default_size(zone.rect.size())
            .show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(zone.rect.size(), Sense::click_and_drag());
                let hovered_now = pointer_idle && hover_pos.is_some_and(|pos| zone.rect.contains(pos));
                if response.hovered() || response.is_pointer_button_down_on() || hovered_now {
                    ui.ctx().set_cursor_icon(zone.cursor);
                }
                if primary_pressed && response.contains_pointer() && response.is_pointer_button_down_on()
                {
                    actions.push(UiAction::StartWindowResize(zone.direction));
                }
            });
    }
}

fn build_resize_zones(screen: Rect, edge: f32, corner: f32) -> [ResizeZone; 8] {
    let min_x = screen.left();
    let min_y = screen.top();
    let max_x = screen.right();
    let max_y = screen.bottom();
    let inner_left = min_x + corner;
    let inner_right = max_x - corner;
    let inner_top = min_y + corner;
    let inner_bottom = max_y - corner;

    [
        ResizeZone {
            id: "codify_resize_nw",
            rect: Rect::from_min_max(Pos2::new(min_x, min_y), Pos2::new(inner_left, inner_top)),
            direction: ResizeDirection::NorthWest,
            cursor: CursorIcon::ResizeNorthWest,
        },
        ResizeZone {
            id: "codify_resize_ne",
            rect: Rect::from_min_max(Pos2::new(inner_right, min_y), Pos2::new(max_x, inner_top)),
            direction: ResizeDirection::NorthEast,
            cursor: CursorIcon::ResizeNorthEast,
        },
        ResizeZone {
            id: "codify_resize_sw",
            rect: Rect::from_min_max(Pos2::new(min_x, inner_bottom), Pos2::new(inner_left, max_y)),
            direction: ResizeDirection::SouthWest,
            cursor: CursorIcon::ResizeSouthWest,
        },
        ResizeZone {
            id: "codify_resize_se",
            rect: Rect::from_min_max(
                Pos2::new(inner_right, inner_bottom),
                Pos2::new(max_x, max_y),
            ),
            direction: ResizeDirection::SouthEast,
            cursor: CursorIcon::ResizeSouthEast,
        },
        ResizeZone {
            id: "codify_resize_n",
            rect: Rect::from_min_max(
                Pos2::new(inner_left, min_y),
                Pos2::new(inner_right, min_y + edge),
            ),
            direction: ResizeDirection::North,
            cursor: CursorIcon::ResizeNorth,
        },
        ResizeZone {
            id: "codify_resize_s",
            rect: Rect::from_min_max(
                Pos2::new(inner_left, max_y - edge),
                Pos2::new(inner_right, max_y),
            ),
            direction: ResizeDirection::South,
            cursor: CursorIcon::ResizeSouth,
        },
        ResizeZone {
            id: "codify_resize_w",
            rect: Rect::from_min_max(
                Pos2::new(min_x, inner_top),
                Pos2::new(min_x + edge, inner_bottom),
            ),
            direction: ResizeDirection::West,
            cursor: CursorIcon::ResizeWest,
        },
        ResizeZone {
            id: "codify_resize_e",
            rect: Rect::from_min_max(
                Pos2::new(max_x - edge, inner_top),
                Pos2::new(max_x, inner_bottom),
            ),
            direction: ResizeDirection::East,
            cursor: CursorIcon::ResizeEast,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::layout::{WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH};
    use egui::{Event, Modifiers, RawInput, Vec2};

    #[test]
    fn resize_zones_cover_edges_and_corners_without_overlap() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT));
        let zones = build_resize_zones(screen, SPACING_XS, SPACING_SM);

        for i in 0..zones.len() {
            assert!(zones[i].rect.width() > 0.0);
            assert!(zones[i].rect.height() > 0.0);
            for j in (i + 1)..zones.len() {
                let overlap = zones[i].rect.intersect(zones[j].rect);
                assert!(
                    overlap.width() <= 0.0 || overlap.height() <= 0.0,
                    "zones {} and {} overlap",
                    zones[i].id,
                    zones[j].id
                );
            }
        }
    }

    #[test]
    fn pressing_south_east_corner_emits_resize_action_unless_maximized() {
        let ctx = egui::Context::default();
        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT);
        let corner_pos = Pos2::new(WINDOW_DEFAULT_WIDTH - 2.0, WINDOW_DEFAULT_HEIGHT - 2.0);
        let mut state = WorkspaceState::default();
        let mut emitted = Vec::new();

        for (step, events) in [
            vec![],
            vec![Event::PointerMoved(corner_pos)],
            vec![Event::PointerButton {
                pos: corner_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        ]
        .into_iter()
        .enumerate()
        {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                time: Some((step + 1) as f64 / 64.0),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                show_window_resizer(&ui.ctx().clone(), &state, &mut emitted);
            });
            out.textures_delta.clear();
        }

        assert!(matches!(
            emitted.as_slice(),
            [UiAction::StartWindowResize(ResizeDirection::SouthEast)]
        ));

        state.is_maximized = true;
        emitted.clear();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(4.0 / 64.0),
            events: vec![Event::PointerButton {
                pos: corner_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            show_window_resizer(&ui.ctx().clone(), &state, &mut emitted);
        });
        out.textures_delta.clear();
        assert!(emitted.is_empty());
    }

    #[test]
    fn hovering_edges_and_corners_sets_resize_cursor_without_clicking() {
        let ctx = egui::Context::default();
        let size = Vec2::new(WINDOW_DEFAULT_WIDTH, WINDOW_DEFAULT_HEIGHT);
        let state = WorkspaceState::default();
        let mut emitted = Vec::new();
        let mut time = 0.0;

        let mut run = |screen_size: Vec2, events: Vec<Event>| {
            time += 1.0 / 64.0;
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen_size)),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                show_window_resizer(&ui.ctx().clone(), &state, &mut emitted);
            });
            out.textures_delta.clear();
            out.platform_output.cursor_icon
        };

        let _ = run(size, vec![]);

        let zones = build_resize_zones(Rect::from_min_size(Pos2::ZERO, size), SPACING_XS, SPACING_SM);
        for zone in &zones {
            let center = zone.rect.center();
            let icon = run(size, vec![Event::PointerMoved(center)]);
            assert_eq!(icon, zone.cursor, "zone {} first hover frame", zone.id);
        }

        let resized = Vec2::new(size.x + 128.0, size.y + 64.0);
        let _ = run(resized, vec![]);
        let resized_zones =
            build_resize_zones(Rect::from_min_size(Pos2::ZERO, resized), SPACING_XS, SPACING_SM);
        for zone in &resized_zones {
            let center = zone.rect.center();
            let icon = run(resized, vec![Event::PointerMoved(center)]);
            assert_eq!(icon, zone.cursor, "resized zone {} hover", zone.id);
        }
    }
}
