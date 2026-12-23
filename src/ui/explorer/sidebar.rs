use crate::constants::editor::FONT_SIZE_UI;
use crate::constants::icons::ICON_SIZE_UI;
use crate::constants::layout::{
    CORNER_RADIUS_SM, SPACING_LG, SPACING_MD, SPACING_SM, SPACING_XS, STROKE_WIDTH_THIN,
};
use crate::i18n::en::{
    ACTION_OPEN_FOLDER, EMPTY_EXPLORER_HINT, MODAL_DELETE_ITEMS_SUFFIX, SIDEBAR_EXPLORER_TITLE,
    TOOLTIP_COLLAPSE_EXPLORER, TOOLTIP_NEW_FILE, TOOLTIP_NEW_FOLDER, TOOLTIP_REFRESH_EXPLORER,
};
use crate::models::explorer::{ContextTargetKind, InlineInputMode};
use crate::state::explorer_tree::ExplorerTreeState;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::explorer::inline_input::{InlineInputOutcome, show_inline_explorer_input};
use crate::ui::explorer::marquee::{
    MarqueeSelectionState, compute_marquee_selection, marquee_state_id, paint_marquee_rect,
    selection_matches,
};
use crate::ui::explorer::tree_row::{TreeRowVisualState, show_tree_row};
use crate::ui::icons::ui::{UiIcon, ui_icon_image};
use crate::ui::layout::sidebar_header::show_sidebar_header;
use crate::ui::layout::sidebar_panel::show_sliding_sidebar_panel;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::show_editor_scroll_area;
use crate::utils::fade::animate_hover_fade;
use crate::utils::path::{get_base_name, get_parent_dir, is_same_or_descendant_path};
use egui::{
    Align, CornerRadius, FontId, Frame, Id, Key, Label, Layout, Margin, Order, PointerButton, Pos2,
    Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};

struct ContextMenuRequest {
    kind: ContextTargetKind,
    path: Option<String>,
    name: Option<String>,
    is_dir: bool,
    pos: Pos2,
}

struct ClickedRowRequest {
    path: String,
    is_dir: bool,
    is_double: bool,
    ctrl_down: bool,
    shift_down: bool,
}

fn can_drop_into_dir(drag_paths: &[String], target_dir: &str) -> bool {
    if drag_paths
        .iter()
        .any(|dragged| is_same_or_descendant_path(target_dir, dragged))
    {
        return false;
    }
    drag_paths
        .iter()
        .any(|dragged| get_parent_dir(dragged) != target_dir)
}

fn draw_drag_badge(ctx: &egui::Context, pos: Pos2, drag_paths: &[String]) {
    let label = if drag_paths.len() == 1 {
        get_base_name(&drag_paths[0])
    } else {
        format!("{} {MODAL_DELETE_ITEMS_SUFFIX}", drag_paths.len())
    };
    egui::Area::new(Id::unique("codify_explorer_drag_badge"))
        .order(Order::Tooltip)
        .interactable(false)
        .fade_in(false)
        .fixed_pos(pos + Vec2::new(SPACING_MD, SPACING_SM))
        .show(ctx, |ui| {
            Frame::new()
                .fill(palette().bg_menu)
                .stroke(Stroke::new(STROKE_WIDTH_THIN, palette().solid_divider()))
                .corner_radius(CornerRadius::same(CORNER_RADIUS_SM))
                .inner_margin(Margin::symmetric(SPACING_SM as i8, SPACING_XS as i8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(label)
                            .font(FontId::proportional(FONT_SIZE_UI))
                            .color(palette().text_bright),
                    );
                });
        });
}

pub fn show_explorer_sidebar(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    visual_width: f32,
    actions: &mut Vec<UiAction>,
) -> Rect {
    show_sliding_sidebar_panel(
        ui,
        "codify_explorer_sidebar",
        state.sidebar_width,
        visual_width,
        |ui| {
            show_sidebar_header(ui, SIDEBAR_EXPLORER_TITLE, None);

            let Some(root_info) = state
                .root
                .as_ref()
                .map(|root| (root.name.clone(), root.path.clone()))
            else {
                show_empty_explorer(ui, state, actions);
                return;
            };

            let (root_name, root_path) = root_info;
            let drag_id = Id::unique("codify_explorer_drag_paths");
            let root_drop_id = Id::unique("codify_explorer_root_drop");
            let last_drop_id = Id::unique("codify_explorer_last_drop");
            let marquee_id = marquee_state_id();
            let mut active_drag: Option<Vec<String>> =
                ui.ctx().data(|d| d.get_temp::<Vec<String>>(drag_id));
            let mut active_marquee: Option<MarqueeSelectionState> =
                ui.ctx().data(|d| d.get_temp::<MarqueeSelectionState>(marquee_id));
            let pointer_pos = ui.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
            let press_origin = ui.input(|i| i.pointer.press_origin());
            let pointer_down = ui.input(|i| i.pointer.primary_down());
            let esc_pressed = ui.input(|i| i.key_pressed(Key::Escape));
            let ctrl_down = ui.input(|i| i.modifiers.command);
            let shift_down = ui.input(|i| i.modifiers.shift);
            let overlay_blocked = state.modal.is_open() || state.menus.is_any_open();
            let mut cancelled_marquee = false;

            if active_drag.is_some() && esc_pressed {
                active_drag = None;
                ui.ctx().data_mut(|d| {
                    d.remove::<Vec<String>>(drag_id);
                    d.remove::<String>(last_drop_id);
                    d.remove::<bool>(root_drop_id);
                });
            }

            if let Some(marquee) = active_marquee.take() {
                if esc_pressed {
                    state.explorer.set_selection(marquee.base_selection);
                    ui.ctx().data_mut(|d| d.remove::<MarqueeSelectionState>(marquee_id));
                    cancelled_marquee = true;
                } else if overlay_blocked {
                    ui.ctx().data_mut(|d| d.remove::<MarqueeSelectionState>(marquee_id));
                } else {
                    let mut updated = marquee;
                    if let Some(pos) = pointer_pos {
                        updated.current = pos;
                    }
                    active_marquee = Some(updated);
                }
            }

            let root_is_drop_preview = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(root_drop_id))
                .unwrap_or(false)
                && active_drag.is_some();
            let root_header_rect =
                show_root_header(ui, &root_name, &root_path, state, root_is_drop_preview);

            let mut inline_outcome = InlineInputOutcome::None;
            let mut clicked_row: Option<ClickedRowRequest> = None;
            let mut empty_clicked = false;
            let mut context_request: Option<ContextMenuRequest> = None;
            let mut started_drag_path: Option<String> = None;
            let mut started_marquee_origin: Option<Pos2> = None;
            let mut hovered_drop_dir: Option<String> = None;
            let mut hovering_root_drop = false;
            let mut row_rects: Vec<(String, Rect)> = Vec::new();

            if let (Some(drag_paths), Some(pos)) = (&active_drag, pointer_pos)
                && root_header_rect.contains(pos)
                && can_drop_into_dir(drag_paths, &root_path)
            {
                hovering_root_drop = true;
                hovered_drop_dir = Some(root_path.clone());
            }

            show_editor_scroll_area(
                ui,
                ScrollArea::vertical()
                    .id_salt("codify_explorer_scroll")
                    .auto_shrink([false, false]),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;

                    let ExplorerTreeState {
                        flattened_rows,
                        inline_input,
                        selected_path,
                        selected_paths,
                        clipboard,
                        ..
                    } = &mut state.explorer;

                    let is_path_selected = |path: &str| {
                        selected_paths.contains(path) || selected_path.as_deref() == Some(path)
                    };
                    let is_row_renaming =
                        |input: Option<&crate::models::explorer::InlineInputState>, path: &str| {
                            input.is_some_and(|i| {
                                i.mode == InlineInputMode::Rename
                                    && i.target_path.as_deref() == Some(path)
                            })
                        };
                    let has_child_inline =
                        |input: Option<&crate::models::explorer::InlineInputState>,
                         row: &crate::models::explorer::FlattenedTreeRow| {
                            row.is_dir
                                && row.is_expanded
                                && input.is_some_and(|i| {
                                    i.mode != InlineInputMode::Rename && i.parent_dir == row.path
                                })
                        };

                    let show_root_inline = inline_input.as_ref().is_some_and(|input| {
                        input.mode != InlineInputMode::Rename && input.parent_dir == root_path
                    });
                    if show_root_inline
                        && let Some(ref mut input) = *inline_input
                    {
                        inline_outcome = show_inline_explorer_input(ui, input, 0);
                    }

                    for (idx, row) in flattened_rows.iter().enumerate() {
                        let is_renaming_this = is_row_renaming(inline_input.as_ref(), &row.path);

                        if is_renaming_this {
                            if let Some(ref mut input) = *inline_input {
                                inline_outcome = show_inline_explorer_input(ui, input, row.depth);
                            }
                        } else {
                            let is_selected = is_path_selected(&row.path);
                            let show_child_inline_here =
                                has_child_inline(inline_input.as_ref(), row);
                            let prev_selected = if idx == 0 {
                                false
                            } else {
                                let prev = &flattened_rows[idx - 1];
                                !has_child_inline(inline_input.as_ref(), prev)
                                    && !is_row_renaming(inline_input.as_ref(), &prev.path)
                                    && is_path_selected(&prev.path)
                            };
                            let next_selected = if show_child_inline_here || idx + 1 >= flattened_rows.len() {
                                false
                            } else {
                                let next = &flattened_rows[idx + 1];
                                !is_row_renaming(inline_input.as_ref(), &next.path)
                                    && is_path_selected(&next.path)
                            };
                            let is_cut = ExplorerTreeState::clipboard_cuts_path(
                                clipboard.as_ref(),
                                &row.path,
                            );
                            let is_drop_target = if let (Some(drag_paths), Some(pos)) =
                                (&active_drag, pointer_pos)
                            {
                                row.is_dir
                                    && ui.clip_rect().contains(pos)
                                    && can_drop_into_dir(drag_paths, &row.path)
                                    && ui
                                        .ctx()
                                        .data(|d| d.get_temp::<String>(last_drop_id))
                                        .as_deref()
                                        == Some(row.path.as_str())
                            } else {
                                false
                            };
                            let row_resp = show_tree_row(
                                ui,
                                row,
                                TreeRowVisualState {
                                    is_selected,
                                    prev_selected,
                                    next_selected,
                                    is_cut,
                                    is_drop_target,
                                },
                            );
                            let resp = row_resp.response;
                            row_rects.push((row.path.clone(), resp.rect));
                            if let (Some(drag_paths), Some(pos)) = (&active_drag, pointer_pos)
                                && row.is_dir
                                && resp.rect.contains(pos)
                                && ui.clip_rect().contains(pos)
                                && can_drop_into_dir(drag_paths, &row.path)
                            {
                                hovered_drop_dir = Some(row.path.clone());
                            }
                            if active_drag.is_none()
                                && active_marquee.is_none()
                                && !cancelled_marquee
                                && inline_input.is_none()
                                && resp.drag_started_by(PointerButton::Primary)
                            {
                                if press_origin
                                    .is_some_and(|origin| origin.x > row_resp.content_rect.right())
                                {
                                    started_marquee_origin = press_origin;
                                } else {
                                    started_drag_path = Some(row.path.clone());
                                }
                            }
                            if resp.double_clicked() {
                                clicked_row = Some(ClickedRowRequest {
                                    path: row.path.clone(),
                                    is_dir: row.is_dir,
                                    is_double: true,
                                    ctrl_down,
                                    shift_down,
                                });
                            } else if resp.clicked() {
                                clicked_row = Some(ClickedRowRequest {
                                    path: row.path.clone(),
                                    is_dir: row.is_dir,
                                    is_double: false,
                                    ctrl_down,
                                    shift_down,
                                });
                            }
                            if resp.secondary_clicked()
                                && let Some(pos) = resp.interact_pointer_pos()
                            {
                                let kind = if row.is_dir {
                                    ContextTargetKind::Folder
                                } else {
                                    ContextTargetKind::File
                                };
                                context_request = Some(ContextMenuRequest {
                                    kind,
                                    path: Some(row.path.clone()),
                                    name: Some(row.name.clone()),
                                    is_dir: row.is_dir,
                                    pos,
                                });
                            }
                        }

                        let show_child_inline = has_child_inline(inline_input.as_ref(), row);
                        if show_child_inline
                            && let Some(ref mut input) = *inline_input
                        {
                            inline_outcome = show_inline_explorer_input(ui, input, row.depth + 1);
                        }
                    }

                    let spare_height = ui.available_height().max(SPACING_LG);
                    let (empty_rect, empty_resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), spare_height),
                        Sense::click_and_drag(),
                    );
                    if let (Some(drag_paths), Some(pos)) = (&active_drag, pointer_pos)
                        && hovered_drop_dir.is_none()
                        && empty_rect.contains(pos)
                        && can_drop_into_dir(drag_paths, &root_path)
                    {
                        hovering_root_drop = true;
                        hovered_drop_dir = Some(root_path.clone());
                    }
                    if active_drag.is_none()
                        && active_marquee.is_none()
                        && !cancelled_marquee
                        && inline_input.is_none()
                        && empty_resp.drag_started_by(PointerButton::Primary)
                    {
                        started_marquee_origin = press_origin.or(pointer_pos);
                    }
                    if empty_resp.clicked() && inline_input.is_none() {
                        empty_clicked = true;
                        ui.memory_mut(|m| {
                            if let Some(focused) = m.focused() {
                                m.surrender_focus(focused);
                            }
                        });
                    }
                    if empty_resp.secondary_clicked()
                        && let Some(pos) = empty_resp.interact_pointer_pos()
                    {
                        context_request = Some(ContextMenuRequest {
                            kind: ContextTargetKind::Empty,
                            path: None,
                            name: None,
                            is_dir: true,
                            pos,
                        });
                    }

                    if let Some(ref marquee) = active_marquee {
                        paint_marquee_rect(ui, marquee.rect());
                    }
                },
            );

            match inline_outcome {
                InlineInputOutcome::Commit => state.commit_inline_input(),
                InlineInputOutcome::Cancel => state.explorer.cancel_inline_input(),
                InlineInputOutcome::None => {}
            }

            if overlay_blocked {
                if active_drag.is_some() && !pointer_down {
                    ui.ctx().data_mut(|d| {
                        d.remove::<Vec<String>>(drag_id);
                        d.remove::<String>(last_drop_id);
                        d.remove::<bool>(root_drop_id);
                    });
                }
            } else {
                let mut ended_marquee = false;
                if active_marquee.is_none()
                    && !cancelled_marquee
                    && let Some(origin) = started_marquee_origin
                {
                    ui.memory_mut(|m| {
                        if let Some(focused) = m.focused() {
                            m.surrender_focus(focused);
                        }
                    });
                    let base_selection = if ctrl_down {
                        state.explorer.selected_list()
                    } else {
                        Vec::new()
                    };
                    active_marquee = Some(MarqueeSelectionState {
                        origin,
                        current: pointer_pos.unwrap_or(origin),
                        base_selection,
                        additive: ctrl_down,
                    });
                    ui.ctx().request_repaint();
                }

                if let Some(marquee) = active_marquee {
                    let next_selection = compute_marquee_selection(&marquee, &row_rects);
                    if !selection_matches(
                        &state.explorer.selected_paths,
                        state.explorer.selected_path.as_deref(),
                        &next_selection,
                    ) {
                        state.explorer.set_selection(next_selection);
                        ui.ctx().request_repaint();
                    }
                    if pointer_down {
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(marquee_id, marquee));
                    } else {
                        ended_marquee = true;
                        ui.ctx()
                            .data_mut(|d| d.remove::<MarqueeSelectionState>(marquee_id));
                    }
                } else {
                    if let Some(drag_row_path) = started_drag_path {
                        let dragged = state.explorer.selection_for_action(&drag_row_path);
                        if !state.explorer.is_selected(&drag_row_path) {
                            state.explorer.select_single(drag_row_path);
                        }
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(drag_id, dragged.clone()));
                        active_drag = Some(dragged);
                    }

                    if let Some(ref drag_paths) = active_drag {
                        if let Some(pos) = pointer_pos {
                            draw_drag_badge(ui.ctx(), pos, drag_paths);
                        }
                        let mut drop_changed = false;
                        ui.ctx().data_mut(|d| {
                            let prev_root = d.get_temp::<bool>(root_drop_id).unwrap_or(false);
                            let prev_drop = d.get_temp::<String>(last_drop_id);
                            drop_changed =
                                prev_root != hovering_root_drop || prev_drop != hovered_drop_dir;
                            d.insert_temp(root_drop_id, hovering_root_drop);
                            if let Some(ref dir) = hovered_drop_dir {
                                d.insert_temp(last_drop_id, dir.clone());
                            } else {
                                d.remove::<String>(last_drop_id);
                            }
                        });
                        if drop_changed {
                            ui.ctx().request_repaint();
                        }
                        if !pointer_down {
                            let to_move = drag_paths.clone();
                            ui.ctx().data_mut(|d| {
                                d.remove::<Vec<String>>(drag_id);
                                d.remove::<String>(last_drop_id);
                                d.remove::<bool>(root_drop_id);
                            });
                            if let Some(target_dir) = hovered_drop_dir {
                                state.move_paths_to_directory(to_move, &target_dir);
                            }
                        }
                    } else {
                        ui.ctx().data_mut(|d| {
                            d.remove::<String>(last_drop_id);
                            d.remove::<bool>(root_drop_id);
                        });
                    }
                }

                if empty_clicked && !ended_marquee && !cancelled_marquee {
                    state.explorer.clear_selection();
                }

                if !ended_marquee
                    && !cancelled_marquee
                    && let Some(click) = clicked_row
                {
                    if click.shift_down {
                        state.explorer.select_range_to(click.path);
                        ui.memory_mut(|m| {
                            if let Some(focused) = m.focused() {
                                m.surrender_focus(focused);
                            }
                        });
                    } else if click.ctrl_down {
                        state.explorer.toggle_select(click.path);
                        ui.memory_mut(|m| {
                            if let Some(focused) = m.focused() {
                                m.surrender_focus(focused);
                            }
                        });
                    } else {
                        state.explorer.select_single(click.path.clone());
                        if click.is_dir {
                            ui.memory_mut(|m| {
                                if let Some(focused) = m.focused() {
                                    m.surrender_focus(focused);
                                }
                            });
                            if !click.is_double {
                                state.toggle_folder(&click.path);
                            }
                        } else {
                            if !click.is_double {
                                ui.memory_mut(|m| {
                                    if let Some(focused) = m.focused() {
                                        m.surrender_focus(focused);
                                    }
                                });
                            }
                            actions.push(UiAction::OpenFilePath {
                                path: click.path,
                                pin: click.is_double,
                            });
                        }
                    }
                }

                if let Some(req) = context_request {
                    ui.memory_mut(|m| {
                        if let Some(focused) = m.focused() {
                            m.surrender_focus(focused);
                        }
                    });
                    if let Some(ref selected) = req.path
                        && !state.explorer.is_selected(selected)
                    {
                        state.explorer.select_single(selected.clone());
                    }
                    state
                        .menus
                        .open_context_menu(req.kind, req.path, req.name, req.is_dir, req.pos);
                }
            }
        },
    )
}

fn show_empty_explorer(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let available = ui.available_rect_before_wrap();
    let empty_resp = ui.interact(
        available,
        ui.scope_id().with("codify_empty_explorer_ctx"),
        Sense::click(),
    );
    if empty_resp.secondary_clicked()
        && let Some(pos) = empty_resp.interact_pointer_pos()
    {
        state
            .menus
            .open_context_menu(ContextTargetKind::Empty, None, None, true, pos);
    }

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(available)
            .layout(Layout::top_down(Align::Center)),
        |ui| {
            ui.add_space(SPACING_MD);
            ui.add(
                Label::new(RichText::new(EMPTY_EXPLORER_HINT).color(palette().text_secondary))
                    .selectable(false)
                    .wrap(),
            );
            ui.add_space(SPACING_SM);

            let btn_galley = ui.painter().layout_no_wrap(
                ACTION_OPEN_FOLDER.to_owned(),
                FontId::proportional(FONT_SIZE_UI),
                palette().text_primary,
            );
            let btn_size = Vec2::new(
                btn_galley.size().x + SPACING_MD * 2.0,
                SPACING_LG,
            );
            let (rect, response) = ui.allocate_exact_size(btn_size, Sense::click());
            let hover_fade = animate_hover_fade(
                ui.ctx(),
                ui.make_persistent_id("explorer_open_folder_hover"),
                response.hovered(),
            );
            let bg = palette().bg_button_secondary.lerp_to_gamma(palette().bg_button_secondary_hover, hover_fade);
            ui.painter()
                .rect_filled(rect, CornerRadius::same(CORNER_RADIUS_SM), bg);
            let text_pos = Pos2::new(
                rect.center().x - btn_galley.size().x * 0.5,
                rect.center().y - btn_galley.size().y * 0.5,
            );
            ui.painter().galley(text_pos, btn_galley, palette().text_primary);

            if response.clicked() {
                actions.push(UiAction::RequestOpenFolder);
            }
        },
    );
}

fn show_root_header(
    ui: &mut egui::Ui,
    root_name: &str,
    root_path: &str,
    state: &mut WorkspaceState,
    is_drop_target: bool,
) -> Rect {
    let header_height = SPACING_LG;
    let width = ui.available_width();
    let (header_rect, header_resp) =
        ui.allocate_exact_size(Vec2::new(width, header_height), Sense::click());

    if is_drop_target {
        ui.painter().rect_filled(
            header_rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_active_row,
        );
        ui.painter().rect_stroke(
            header_rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            Stroke::new(STROKE_WIDTH_THIN, palette().text_accent),
            StrokeKind::Inside,
        );
    }

    if header_resp.secondary_clicked()
        && let Some(pos) = header_resp.interact_pointer_pos()
    {
        state.menus.open_context_menu(
            ContextTargetKind::Root,
            Some(root_path.to_owned()),
            Some(root_name.to_owned()),
            true,
            pos,
        );
    }

    let pointer_in_header = ui.input(|input| {
        input
            .pointer
            .hover_pos()
            .is_some_and(|pos| header_rect.contains(pos))
    });

    let mut header_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(header_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    header_ui.add_space(SPACING_SM);
    header_ui.add(
        Label::new(
            RichText::new(root_name.to_uppercase())
                .strong()
                .color(palette().text_bright),
        )
        .selectable(false)
        .truncate(),
    );

    let actions_opacity = animate_hover_fade(
        header_ui.ctx(),
        header_ui.make_persistent_id("codify_explorer_header_actions"),
        pointer_in_header,
    );
    if actions_opacity > 0.0 {
        header_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.set_opacity(actions_opacity);
            ui.add_space(SPACING_XS);
            if draw_header_icon_btn(
                ui,
                UiIcon::CollapseAll,
                TOOLTIP_COLLAPSE_EXPLORER,
                "collapse_all",
            )
            .clicked()
            {
                state.collapse_explorer();
            }
            if draw_header_icon_btn(
                ui,
                UiIcon::Refresh,
                TOOLTIP_REFRESH_EXPLORER,
                "refresh",
            )
            .clicked()
            {
                state.refresh_explorer();
            }
            if draw_header_icon_btn(
                ui,
                UiIcon::NewFolder,
                TOOLTIP_NEW_FOLDER,
                "new_folder",
            )
            .clicked()
            {
                state.explorer.begin_inline_new_folder(root_path.to_owned());
            }
            if draw_header_icon_btn(
                ui,
                UiIcon::NewFile,
                TOOLTIP_NEW_FILE,
                "new_file",
            )
            .clicked()
            {
                state.explorer.begin_inline_new_file(root_path.to_owned());
            }
        });
    }

    header_rect
}

fn draw_header_icon_btn(
    ui: &mut egui::Ui,
    icon: UiIcon,
    tooltip: &str,
    id_salt: &str,
) -> Response {
    let size = Vec2::splat(ICON_SIZE_UI);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response.on_hover_text(tooltip);
    let hover_fade = animate_hover_fade(
        ui.ctx(),
        ui.make_persistent_id(("explorer_header_btn", id_salt)),
        response.hovered(),
    );
    if hover_fade > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            palette().bg_hover.gamma_multiply(hover_fade),
        );
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(ICON_SIZE_UI));
    ui_icon_image(icon, ICON_SIZE_UI, palette().text_primary).paint_at(ui, icon_rect);
    response
}
