use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::constants::animation::{
    CARET_BLINK_INTERVAL_MS, MULTI_CLICK_TIMEOUT_SEC, SCROLLBAR_MIN_VISIBLE_RATIO,
};
use crate::constants::editor::GUTTER_MIN_WIDTH;
use crate::constants::layout::{
    CORNER_RADIUS_SM, MULTI_CLICK_DISTANCE_PX, SCROLLBAR_HANDLE_MIN_LENGTH, SCROLLBAR_WIDTH,
    SPACING_LG, SPACING_MD, SPACING_SM, SPACING_XS, STROKE_WIDTH_THICK,
};
use crate::editor::buffer::{CursorMove, EditorBuffer};
use crate::editor::highlighter::{HighlightSpan, SyntaxHighlighter};
use crate::editor::pairs;
use crate::editor::viewport::SmoothScroll2D;
use crate::models::editor::LanguageId;
use crate::state::agent::AgentCaretState;
use crate::state::tabs::OpenTab;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::scroll::read_mouse_wheel_delta;
use crate::ui::theme::colors::{is_light_mode, palette};
use crate::ui::theme::style::window_corner_radius;
use crate::utils::fade::idle_fade_opacity;
use egui::text::{CCursor, CharIndex, LayoutJob};
use egui::{
    Align, CornerRadius, CursorIcon, Event, EventFilter, FontId, Galley, Id, Key, Modifiers,
    PointerButton, Pos2, Rect, Sense, Stroke, TextFormat, Vec2,
};

pub fn show_code_view(
    ui: &mut egui::Ui,
    state: &mut WorkspaceState,
    tab_index: usize,
    highlighter: &SyntaxHighlighter,
    actions: &mut Vec<UiAction>,
) {
    let full_rect = ui.available_rect_before_wrap();
    if full_rect.width() <= 0.0 || full_rect.height() <= 0.0 {
        return;
    }

    let editor_font_size = state.settings.editor_font_size;
    let line_height_factor = state.settings.line_height_factor;
    let show_line_numbers = state.settings.show_line_numbers;
    let auto_close_pairs = state.settings.auto_close_pairs;
    let word_wrap = state.settings.word_wrap;
    let tab_size = state.settings.tab_size;
    let indent_unit = state.settings.indent_unit();

    let font = FontId::monospace(editor_font_size);
    let char_width = ui
        .fonts_mut(|f| f.glyph_width(&font, 'M'))
        .max(SPACING_SM);
    let line_height = (editor_font_size * line_height_factor).round();

    let (line_count, tab_id) = match state.tabs.tabs.get(tab_index) {
        Some(tab) => (tab.buffer.line_count(), tab.id.clone()),
        None => return,
    };

    let digits = (line_count.max(1) as f32).log10().floor() as usize + 1;
    let gutter_width = if show_line_numbers {
        GUTTER_MIN_WIDTH.max((digits + 2) as f32 * char_width + SPACING_MD)
    } else {
        0.0
    };

    let gutter_rect = Rect::from_min_max(
        full_rect.min,
        Pos2::new(
            (full_rect.left() + gutter_width).min(full_rect.right()),
            full_rect.bottom(),
        ),
    );
    let code_rect = Rect::from_min_max(
        Pos2::new(gutter_rect.right(), full_rect.top()),
        full_rect.max,
    );

    let wrap_width = (code_rect.width() - SPACING_SM * 2.0).max(char_width);
    let wrap_cols = (wrap_width / char_width).floor().max(1.0) as usize;
    let wrap_epoch = if word_wrap {
        wrap_width.round() as u32
    } else {
        0
    };
    let style_epoch = ((editor_font_size.to_bits() as u64) << 32)
        ^ ((line_height_factor.to_bits() as u64) << 8)
        ^ ((tab_size as u64) << 1)
        ^ ((word_wrap as u64) << 4)
        ^ ((wrap_epoch as u64) << 16)
        ^ (is_light_mode() as u64);

    let font_atlas_epoch = state.font_atlas_epoch;
    if let Some(tab) = state.tabs.tabs.get_mut(tab_index) {
        tab.galley_cache.sync(
            &tab.buffer,
            tab.language,
            ui.ctx().pixels_per_point(),
            style_epoch,
            font_atlas_epoch,
        );
    }

    let modal_blocked = state.modal.is_open() || state.menus.is_any_open();
    let (agent_caret_state, agent_blink_wait) =
        state.agent.agent_caret_state(&tab_id, Instant::now());
    let is_agent_typing_active = agent_caret_state != AgentCaretState::Inactive;

    let pre_max_line_cols = if word_wrap {
        0
    } else {
        state
            .tabs
            .tabs
            .get_mut(tab_index)
            .map(|tab| tab.buffer.max_visual_cols())
            .unwrap_or(0)
    };
    let pre_scroll = if word_wrap {
        let total_h = state
            .tabs
            .tabs
            .get(tab_index)
            .map(|tab| total_wrapped_height(tab, line_count, line_height, wrap_cols, tab_size))
            .unwrap_or(line_height);
        compute_wrapped_scroll_bounds(code_rect, total_h)
    } else {
        compute_scroll_bounds(code_rect, line_count, pre_max_line_cols, char_width, line_height)
    };
    let (pre_v_track, pre_h_track) = compute_scrollbar_tracks(code_rect, pre_scroll);
    let pointer_in_scrollbar = ui
        .input(|i| i.pointer.interact_pos())
        .is_some_and(|pos| {
            pre_v_track.is_some_and(|r| {
                scrollbar_hit_rect(ScrollbarAxis::Vertical, r, code_rect).contains(pos)
            }) || pre_h_track.is_some_and(|r| {
                scrollbar_hit_rect(ScrollbarAxis::Horizontal, r, code_rect).contains(pos)
            })
        });

    let editor_id = Id::unique("codify_code_editor").with(&tab_id);
    let gutter_id = Id::unique("codify_code_gutter").with(&tab_id);

    let code_response = ui.interact(code_rect, editor_id, Sense::click_and_drag());
    let gutter_response = ui.interact(gutter_rect, gutter_id, Sense::click_and_drag());

    if !modal_blocked && code_response.hovered() && !pointer_in_scrollbar {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }

    if state.pending_editor_focus && !modal_blocked {
        state.pending_editor_focus = false;
        ui.memory_mut(|m| m.request_focus(editor_id));
    }

    let pointer_clicked_inside = !modal_blocked
        && (((code_response.clicked() || code_response.drag_started()) && !pointer_in_scrollbar)
            || gutter_response.clicked());
    if pointer_clicked_inside {
        ui.memory_mut(|m| m.request_focus(editor_id));
    }

    let has_selection_or_extra = state.tabs.tabs.get(tab_index).is_some_and(|tab| {
        tab.buffer.selection_range().is_some() || tab.buffer.has_extra_cursors()
    });
    let editor_focused = ui.memory(|m| m.has_focus(editor_id)) && !modal_blocked;
    if editor_focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                editor_id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: has_selection_or_extra,
                },
            );
        });
    }

    let now = ui.input(|i| i.time);
    let activity_id = editor_id.with("caret_activity");
    let mut last_activity = ui
        .ctx()
        .data(|d| d.get_temp::<f64>(activity_id))
        .unwrap_or(now);
    if code_response.gained_focus() || pointer_clicked_inside {
        last_activity = now;
    }

    let click_state_id = editor_id.with("click_selection_state");
    let mut click_state = ui
        .ctx()
        .data(|d| d.get_temp::<ClickSelectionState>(click_state_id))
        .unwrap_or_default();

    let mut cursor_moved_by_input = false;
    let mut buffer_modified = false;
    let mut pending_context_menu_pos: Option<Pos2> = None;

    if let Some(tab) = state.tabs.tabs.get_mut(tab_index) {
        let shift_held = ui.input(|i| i.modifiers.shift);
        let hit_grid = TextHitGrid {
            code_rect,
            scroll_x: if word_wrap { 0.0 } else { tab.scroll.current_x },
            scroll_y: tab.scroll.current_y,
            line_height,
            char_width,
        };
        let hit_line_at = |tab: &OpenTab, pos_y: f32, top: f32| -> usize {
            if word_wrap {
                line_at_wrapped_y(tab, pos_y - top + hit_grid.scroll_y, line_count, line_height, wrap_cols, tab_size)
            } else {
                hit_grid.line_at(pos_y, top, line_count)
            }
        };
        let hit_char_at = |ui: &egui::Ui, tab: &mut OpenTab, pos: Pos2, floor_glyph: bool| -> usize {
            if word_wrap {
                let line_idx = hit_line_at(tab, pos.y, code_rect.top());
                let line_y = line_top_wrapped_y(tab, line_idx, line_height, wrap_cols, tab_size);
                let line_len = tab.buffer.line_visible_len(line_idx);
                if line_len == 0 {
                    return tab.buffer.line_col_to_char(line_idx, 0);
                }
                highlighter.ensure_highlighted_through(
                    &mut tab.highlight_cache,
                    &tab.buffer,
                    tab.language,
                    &tab.name,
                    line_idx + 1,
                );
                let galley = get_or_build_code_galley(
                    ui,
                    tab,
                    highlighter,
                    line_idx,
                    &font,
                    indent_unit,
                    Some(wrap_width),
                );
                let rel_x = (pos.x - (code_rect.left() + SPACING_SM)).max(0.0);
                let rel_y = (pos.y - (code_rect.top() + line_y - hit_grid.scroll_y)).max(0.0);
                let expanded_col = galley.cursor_from_pos(Vec2::new(rel_x, rel_y)).index;
                let char_col =
                    expanded_col_to_raw_col(&tab.buffer, line_idx, expanded_col.into(), tab_size);
                tab.buffer.line_col_to_char(line_idx, char_col)
            } else {
                hit_grid.char_at(&tab.buffer, pos, floor_glyph)
            }
        };

        if !modal_blocked
            && ui.input(|i| i.pointer.primary_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            if code_response.hovered() && !pointer_in_scrollbar {
                ui.memory_mut(|m| m.request_focus(editor_id));
                let click_count = if shift_held {
                    1
                } else {
                    next_click_count(&click_state, now, pos)
                };
                click_state.last_click_time = now;
                click_state.last_click_pos = pos;
                click_state.click_count = click_count;
                match click_count {
                    3 => {
                        let line = hit_line_at(tab, pos.y, code_rect.top());
                        tab.buffer.select_line(line);
                        click_state.drag_mode = DragSelectionMode::Line { anchor_line: line };
                    }
                    2 => {
                        let hit_char = hit_char_at(ui, tab, pos, true);
                        if let Some((anchor_start, anchor_end)) =
                            tab.buffer.word_bounds_at(hit_char)
                        {
                            tab.buffer.select_range(anchor_start, anchor_end);
                            click_state.drag_mode = DragSelectionMode::Word {
                                anchor_start,
                                anchor_end,
                            };
                        } else {
                            tab.buffer
                                .set_cursor(hit_char.min(tab.buffer.len_chars()), false);
                            click_state.drag_mode = DragSelectionMode::Char;
                        }
                    }
                    _ => {
                        let click_char = hit_char_at(ui, tab, pos, false);
                        tab.buffer.set_cursor(click_char, shift_held);
                        click_state.drag_mode = DragSelectionMode::Char;
                    }
                }
                ui.ctx()
                    .data_mut(|d| d.insert_temp(click_state_id, click_state));
                last_activity = now;
            } else if gutter_response.hovered() {
                ui.memory_mut(|m| m.request_focus(editor_id));
                let clicked_line = hit_line_at(tab, pos.y, gutter_rect.top());
                tab.buffer.select_line(clicked_line);
                click_state.click_count = 0;
                click_state.drag_mode = DragSelectionMode::Line {
                    anchor_line: clicked_line,
                };
                ui.ctx()
                    .data_mut(|d| d.insert_temp(click_state_id, click_state));
                last_activity = now;
            }
        } else if !modal_blocked
            && code_response.dragged_by(PointerButton::Primary)
            && let Some(pos) = code_response.interact_pointer_pos()
        {
            match click_state.drag_mode {
                DragSelectionMode::Char => {
                    let drag_char = hit_char_at(ui, tab, pos, false);
                    tab.buffer.set_cursor(drag_char, true);
                }
                DragSelectionMode::Word {
                    anchor_start,
                    anchor_end,
                } => {
                    let drag_char = hit_char_at(ui, tab, pos, true);
                    extend_word_selection(&mut tab.buffer, anchor_start, anchor_end, drag_char);
                }
                DragSelectionMode::Line { anchor_line } => {
                    let drag_line = hit_line_at(tab, pos.y, code_rect.top());
                    tab.buffer.select_line_range(anchor_line, drag_line);
                }
            }
            cursor_moved_by_input = true;
        } else if !modal_blocked
            && gutter_response.dragged_by(PointerButton::Primary)
            && let Some(pos) = gutter_response.interact_pointer_pos()
        {
            let drag_line = hit_line_at(tab, pos.y, gutter_rect.top());
            let anchor_line = match click_state.drag_mode {
                DragSelectionMode::Line { anchor_line } => anchor_line,
                _ => drag_line,
            };
            tab.buffer.select_line_range(anchor_line, drag_line);
            cursor_moved_by_input = true;
        }

        if !modal_blocked
            && code_response.secondary_clicked()
            && !pointer_in_scrollbar
            && let Some(pos) = code_response
                .interact_pointer_pos()
                .or_else(|| ui.input(|i| i.pointer.interact_pos()))
        {
            ui.memory_mut(|m| m.request_focus(editor_id));
            let click_char = hit_char_at(ui, tab, pos, false);
            let inside_selection = tab
                .buffer
                .selection_range()
                .is_some_and(|sel| click_char >= sel.start_char && click_char <= sel.end_char);
            if !inside_selection {
                tab.buffer.set_cursor(click_char, false);
            }
            last_activity = now;
            pending_context_menu_pos = Some(pos);
        }

        if editor_focused {
            tab.buffer.set_tab_size(tab_size);
            let visible_page_lines = (code_rect.height() / line_height).floor().max(1.0) as usize;
            let events = ui.input(|i| i.events.clone());
            for event in events {
                match event {
                    Event::Text(text) | Event::Ime(egui::ImeEvent::Commit(text)) => {
                        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                        if !clean.is_empty() {
                            handle_text_input(&mut tab.buffer, tab.language, &clean, auto_close_pairs);
                            buffer_modified = true;
                            cursor_moved_by_input = true;
                        }
                    }
                    Event::Paste(pasted) => {
                        if !pasted.is_empty() {
                            tab.buffer.paste_text(&pasted);
                            buffer_modified = true;
                            cursor_moved_by_input = true;
                        }
                    }
                    Event::Copy => {
                        let copied = tab.buffer.copy_selection_or_line();
                        ui.ctx().copy_text(copied);
                    }
                    Event::Cut => {
                        let cut = tab.buffer.cut_selection_or_line();
                        ui.ctx().copy_text(cut);
                        buffer_modified = true;
                        cursor_moved_by_input = true;
                    }
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let ctrl = modifiers.ctrl || modifiers.command;
                        let shift = modifiers.shift;
                        let alt = modifiers.alt;
                        match key {
                            Key::Escape => {
                                if tab.buffer.clear_extra_cursors() {
                                    ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                                    cursor_moved_by_input = true;
                                } else if tab.buffer.selection_range().is_some() {
                                    tab.buffer.set_cursor(tab.buffer.cursor_char(), false);
                                    ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                                    cursor_moved_by_input = true;
                                }
                            }
                            Key::ArrowLeft if !alt => {
                                let mv = if ctrl {
                                    CursorMove::WordLeft
                                } else {
                                    CursorMove::Left
                                };
                                tab.buffer.move_cursor(mv, shift);
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowRight if !alt => {
                                let mv = if ctrl {
                                    CursorMove::WordRight
                                } else {
                                    CursorMove::Right
                                };
                                tab.buffer.move_cursor(mv, shift);
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowUp if alt && !ctrl && !shift => {
                                tab.buffer.move_lines(false);
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowDown if alt && !ctrl && !shift => {
                                tab.buffer.move_lines(true);
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowUp if alt && shift && !ctrl => {
                                tab.buffer.duplicate_lines(false);
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowDown if alt && shift && !ctrl => {
                                tab.buffer.duplicate_lines(true);
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowUp if !ctrl && !alt => {
                                tab.buffer.move_cursor(CursorMove::Up, shift);
                                cursor_moved_by_input = true;
                            }
                            Key::ArrowDown if !ctrl && !alt => {
                                tab.buffer.move_cursor(CursorMove::Down, shift);
                                cursor_moved_by_input = true;
                            }
                            Key::Home if !alt => {
                                let mv = if ctrl {
                                    CursorMove::DocumentStart
                                } else {
                                    CursorMove::LineStart
                                };
                                tab.buffer.move_cursor(mv, shift);
                                cursor_moved_by_input = true;
                            }
                            Key::End if !alt => {
                                let mv = if ctrl {
                                    CursorMove::DocumentEnd
                                } else {
                                    CursorMove::LineEnd
                                };
                                tab.buffer.move_cursor(mv, shift);
                                cursor_moved_by_input = true;
                            }
                            Key::PageUp if !alt => {
                                tab.buffer
                                    .move_cursor(CursorMove::PageUp(visible_page_lines), shift);
                                cursor_moved_by_input = true;
                            }
                            Key::PageDown if !alt => {
                                tab.buffer
                                    .move_cursor(CursorMove::PageDown(visible_page_lines), shift);
                                cursor_moved_by_input = true;
                            }
                            Key::Enter if !alt => {
                                if ctrl && shift {
                                    tab.buffer.insert_line_above();
                                } else if ctrl {
                                    tab.buffer.insert_line_below();
                                } else {
                                    handle_enter_key(&mut tab.buffer, tab.language);
                                }
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::Backspace if !alt => {
                                handle_backspace_key(&mut tab.buffer, tab.language, ctrl);
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::Delete if !alt => {
                                tab.buffer.delete_forward(ctrl);
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::Tab if !ctrl && !alt => {
                                if shift {
                                    tab.buffer.unindent();
                                } else {
                                    tab.buffer.indent();
                                }
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            Key::Slash if ctrl && !alt => {
                                if let Some((prefix, suffix)) = pairs::comment_tokens(tab.language) {
                                    tab.buffer.toggle_line_comment(prefix, suffix);
                                    buffer_modified = true;
                                    cursor_moved_by_input = true;
                                }
                            }
                            Key::L if ctrl && !shift && !alt => {
                                let (line, _) = tab.buffer.cursor_line_col();
                                tab.buffer.select_line(line);
                                cursor_moved_by_input = true;
                            }
                            Key::D if ctrl && !shift && !alt => {
                                if tab.buffer.add_next_occurrence() {
                                    cursor_moved_by_input = true;
                                }
                            }
                            Key::A if ctrl && !shift && !alt => {
                                tab.buffer.select_all();
                                cursor_moved_by_input = true;
                            }
                            Key::Z if ctrl && !alt => {
                                if shift {
                                    if tab.buffer.redo() {
                                        buffer_modified = true;
                                        cursor_moved_by_input = true;
                                    }
                                } else if tab.buffer.undo() {
                                    buffer_modified = true;
                                    cursor_moved_by_input = true;
                                }
                            }
                            Key::Y if ctrl && !shift && !alt && tab.buffer.redo() => {
                                buffer_modified = true;
                                cursor_moved_by_input = true;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    if let Some(pos) = pending_context_menu_pos {
        state.menus.open_editor_context_menu(pos);
    }

    if buffer_modified || cursor_moved_by_input {
        last_activity = now;
    }
    ui.ctx().data_mut(|d| d.insert_temp(activity_id, last_activity));

    if buffer_modified {
        actions.push(UiAction::EditorModified);
    }

    let scroll_to_match = state.pending_scroll_to_match;
    if scroll_to_match {
        state.pending_scroll_to_match = false;
    }

    let scroll_to_agent_cursor = state
        .pending_scroll_to_cursor_tab
        .as_deref()
        .is_some_and(|pending| pending == tab_id);
    if scroll_to_agent_cursor {
        state.pending_scroll_to_cursor_tab = None;
    }

    let (line_count, max_line_cols) = if buffer_modified {
        state
            .tabs
            .tabs
            .get_mut(tab_index)
            .map(|tab| {
                let lc = tab.buffer.line_count();
                let mc = if word_wrap {
                    0
                } else {
                    tab.buffer.max_visual_cols()
                };
                (lc, mc)
            })
            .unwrap_or((line_count, pre_max_line_cols))
    } else {
        (line_count, pre_max_line_cols)
    };

    let scroll_metrics = if word_wrap {
        let total_h = state
            .tabs
            .tabs
            .get(tab_index)
            .map(|tab| total_wrapped_height(tab, line_count, line_height, wrap_cols, tab_size))
            .unwrap_or(line_height);
        compute_wrapped_scroll_bounds(code_rect, total_h)
    } else {
        compute_scroll_bounds(code_rect, line_count, max_line_cols, char_width, line_height)
    };
    let max_scroll_x = scroll_metrics.max_x;
    let max_scroll_y = scroll_metrics.max_y;

    let (wheel_delta, wheel_shift, wheel_cmd) =
        if !modal_blocked && (code_response.hovered() || gutter_response.hovered()) {
            (
                read_mouse_wheel_delta(ui),
                ui.input(|i| i.modifiers.shift),
                ui.input(|i| i.modifiers.command),
            )
        } else {
            (Vec2::ZERO, false, false)
        };
    let dt = ui.input(|i| i.stable_dt);

    if wheel_cmd && wheel_delta.y != 0.0 {
        if wheel_delta.y > 0.0 {
            actions.push(UiAction::ZoomIn);
        } else {
            actions.push(UiAction::ZoomOut);
        }
    }

    if let Some(tab) = state.tabs.tabs.get_mut(tab_index) {
        if word_wrap {
            tab.scroll.current_x = 0.0;
            tab.scroll.target_x = 0.0;
        }
        tab.scroll.clamp_targets(max_scroll_x, max_scroll_y);

        if wheel_delta != Vec2::ZERO && !wheel_cmd {
            let (dx, dy) = if wheel_shift && wheel_delta.x == 0.0 && !word_wrap {
                (wheel_delta.y, 0.0)
            } else if word_wrap {
                (0.0, wheel_delta.y)
            } else {
                (wheel_delta.x, wheel_delta.y)
            };
            tab.scroll
                .add_wheel_delta(dx, dy, max_scroll_x, max_scroll_y);
        }

        if cursor_moved_by_input || scroll_to_match || scroll_to_agent_cursor {
            if word_wrap {
                let (cursor_line, cursor_col) = tab.buffer.cursor_line_col();
                let line_y = line_top_wrapped_y(tab, cursor_line, line_height, wrap_cols, tab_size);
                let cursor_row_top = if tab.buffer.line_visible_len(cursor_line) > 0 {
                    highlighter.ensure_highlighted_through(
                        &mut tab.highlight_cache,
                        &tab.buffer,
                        tab.language,
                        &tab.name,
                        cursor_line + 1,
                    );
                    let galley = get_or_build_code_galley(
                        ui,
                        tab,
                        highlighter,
                        cursor_line,
                        &font,
                        indent_unit,
                        Some(wrap_width),
                    );
                    let exp_col = raw_col_to_expanded_col(&tab.buffer, cursor_line, cursor_col, tab_size);
                    galley.pos_from_cursor(CCursor::new(exp_col)).top()
                } else {
                    0.0
                };
                let cursor_top = line_y + cursor_row_top;
                let cursor_bottom = cursor_top + line_height;
                if cursor_top < tab.scroll.target_y {
                    tab.scroll.target_y = cursor_top.clamp(0.0, max_scroll_y);
                } else if cursor_bottom > tab.scroll.target_y + code_rect.height() {
                    tab.scroll.target_y = (cursor_bottom - code_rect.height()).clamp(0.0, max_scroll_y);
                }
            } else {
                ensure_cursor_visible(
                    &mut tab.scroll,
                    &tab.buffer,
                    code_rect,
                    line_height,
                    char_width,
                    max_scroll_x,
                    max_scroll_y,
                );
            }
        }

        if tab.scroll.step(dt) {
            ui.ctx().request_repaint();
        }
    }

    ui.painter().rect_filled(
        full_rect,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 0,
            se: window_corner_radius(state.is_maximized),
        },
        palette().bg_editor,
    );

    let active_match_index = state.find.active_match_index;
    let find_matches = if state.find.is_open {
        state.find.matches.as_slice()
    } else {
        &[]
    };

    let (scroll_x, scroll_y) = match state.tabs.tabs.get(tab_index) {
        Some(tab) => (
            if word_wrap { 0.0 } else { tab.scroll.current_x },
            tab.scroll.current_y,
        ),
        None => return,
    };

    let (first_visible, last_visible, first_visible_y) = if word_wrap {
        let Some(tab) = state.tabs.tabs.get(tab_index) else {
            return;
        };
        visible_wrapped_range(
            tab,
            line_count,
            scroll_y,
            code_rect.height(),
            line_height,
            wrap_cols,
            tab_size,
        )
    } else {
        let first = (scroll_y / line_height).floor().max(0.0) as usize;
        let last = (((scroll_y + code_rect.height()) / line_height).ceil().max(1.0) as usize)
            .min(line_count);
        (first, last, first as f32 * line_height)
    };

    let Some(tab) = state.tabs.tabs.get_mut(tab_index) else {
        return;
    };

    highlighter.ensure_highlighted_through(
        &mut tab.highlight_cache,
        &tab.buffer,
        tab.language,
        &tab.name,
        last_visible,
    );

    let (cursor_line, cursor_col) = tab.buffer.cursor_line_col();
    let all_cursors = tab.buffer.all_cursors();
    let all_cursor_lc: Vec<(usize, usize)> = all_cursors
        .iter()
        .map(|cur| tab.buffer.char_to_line_col(cur.cursor))
        .collect();
    let all_selections = tab.buffer.all_selections();
    let all_sel_lc: Vec<((usize, usize), (usize, usize))> = all_selections
        .iter()
        .map(|sel| {
            (
                tab.buffer.char_to_line_col(sel.start_char),
                tab.buffer.char_to_line_col(sel.end_char),
            )
        })
        .collect();
    let has_any_selection = !all_selections.is_empty();
    let has_extra_cursors = tab.buffer.has_extra_cursors();
    let brackets = tab.buffer.matching_brackets();
    let bracket_positions = brackets.map(|(a, b)| {
        (
            tab.buffer.char_to_line_col(a),
            tab.buffer.char_to_line_col(b),
        )
    });

    let gutter_painter = ui.painter_at(gutter_rect);
    let code_painter = ui.painter_at(code_rect);
    let text_origin_x = code_rect.left() + SPACING_SM - scroll_x;

    let visible_start_char = tab.buffer.line_col_to_char(first_visible, 0);
    let visible_end_char = if last_visible < line_count {
        tab.buffer.line_col_to_char(last_visible, 0)
    } else {
        tab.buffer.len_chars()
    };
    let mut match_cursor = find_matches.partition_point(|m| m.end_char <= visible_start_char);

    if editor_focused {
        let cursor_y = if word_wrap {
            code_rect.top() + line_top_wrapped_y(tab, cursor_line, line_height, wrap_cols, tab_size) - scroll_y
        } else {
            code_rect.top() + cursor_line as f32 * line_height - scroll_y
        };
        let cursor_vx = tab.buffer.line_visual_col(cursor_line, cursor_col) as f32;
        let caret_x = text_origin_x + cursor_vx * char_width;
        ui.ctx().output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: code_rect,
                cursor_rect: Rect::from_min_size(
                    Pos2::new(caret_x, cursor_y),
                    Vec2::new(STROKE_WIDTH_THICK, line_height),
                ),
                should_interrupt_composition: false,
            });
        });
    }

    let elapsed_ms = ((now - last_activity).max(0.0) * 1000.0) as u64;
    let any_caret_on_screen = editor_focused || is_agent_typing_active;
    let blink_on = if any_caret_on_screen {
        match agent_caret_state {
            AgentCaretState::Solid => true,
            AgentCaretState::BlinkOn => {
                let wait =
                    agent_blink_wait.unwrap_or(Duration::from_millis(CARET_BLINK_INTERVAL_MS));
                ui.ctx().request_repaint_after(wait);
                true
            }
            AgentCaretState::BlinkOff => {
                let wait =
                    agent_blink_wait.unwrap_or(Duration::from_millis(CARET_BLINK_INTERVAL_MS));
                ui.ctx().request_repaint_after(wait);
                false
            }
            AgentCaretState::Inactive => {
                ui.ctx()
                    .request_repaint_after(Duration::from_millis(CARET_BLINK_INTERVAL_MS));
                elapsed_ms < CARET_BLINK_INTERVAL_MS
                    || ((elapsed_ms - CARET_BLINK_INTERVAL_MS) / CARET_BLINK_INTERVAL_MS)
                        .is_multiple_of(2)
            }
        }
    } else {
        false
    };

    let mut next_y = first_visible_y;
    for line_idx in first_visible..last_visible {
        let y = code_rect.top() + next_y - scroll_y;
        let line_len_chars = tab.buffer.line_visible_len(line_idx);
        let code_galley = if line_len_chars > 0 {
            Some(get_or_build_code_galley(
                ui,
                tab,
                highlighter,
                line_idx,
                &font,
                indent_unit,
                word_wrap.then_some(wrap_width),
            ))
        } else {
            None
        };
        let visual_line_h = if word_wrap {
            code_galley
                .as_ref()
                .map(|g| g.size().y.max(line_height))
                .unwrap_or(line_height)
        } else {
            line_height
        };
        let line_rect = Rect::from_min_size(
            Pos2::new(code_rect.left(), y),
            Vec2::new(code_rect.width(), visual_line_h),
        );

        let is_cursor_line = line_idx == cursor_line;
        if is_cursor_line && !has_any_selection && !has_extra_cursors {
            code_painter.rect_filled(line_rect, 0.0, palette().editor_active_line);
        }

        if show_line_numbers {
            let gutter_galley =
                if let Some(cached) = tab.galley_cache.gutter_galley(line_idx, is_cursor_line) {
                    Arc::clone(cached)
                } else {
                    let gutter_color = if is_cursor_line {
                        palette().editor_gutter_active
                    } else {
                        palette().editor_gutter_text
                    };
                    let galley = ui.fonts_mut(|f| {
                        f.layout_no_wrap((line_idx + 1).to_string(), font.clone(), gutter_color)
                    });
                    tab.galley_cache
                        .store_gutter_galley(line_idx, is_cursor_line, Arc::clone(&galley));
                    galley
                };
            let gutter_pos = Pos2::new(
                gutter_rect.right() - SPACING_MD - gutter_galley.size().x,
                y + (line_height - gutter_galley.size().y) * 0.5,
            );
            gutter_painter.galley(gutter_pos, gutter_galley, palette().editor_gutter_text);
        }

        let text_y = if word_wrap {
            y
        } else if let Some(ref g) = code_galley {
            y + (line_height - g.size().y) * 0.5
        } else {
            y
        };

        for &((s_line, s_col), (e_line, e_col)) in &all_sel_lc {
            if line_idx < s_line || line_idx > e_line {
                continue;
            }
            let col_start = if line_idx == s_line { s_col } else { 0 };
            let col_end = if line_idx == e_line {
                e_col
            } else {
                line_len_chars + 1
            };
            if col_end <= col_start {
                continue;
            }
            if word_wrap {
                if let Some(ref galley) = code_galley {
                    let exp_s = raw_col_to_expanded_col(&tab.buffer, line_idx, col_start.min(line_len_chars), tab_size);
                    let exp_e = raw_col_to_expanded_col(&tab.buffer, line_idx, col_end.min(line_len_chars), tab_size);
                    paint_wrapped_range(
                        &code_painter,
                        galley,
                        &WrappedRangePaintSpec {
                            origin: Pos2::new(text_origin_x, text_y),
                            start_exp: exp_s,
                            end_exp: exp_e,
                            extend_eol: col_end > line_len_chars,
                            char_width,
                            color: palette().editor_selection,
                            radius: CornerRadius::ZERO,
                        },
                    );
                } else {
                    let sel_rect = Rect::from_min_size(
                        Pos2::new(text_origin_x, y),
                        Vec2::new(char_width * 0.5, line_height),
                    );
                    code_painter.rect_filled(sel_rect, 0.0, palette().editor_selection);
                }
            } else {
                let vx1 = tab.buffer.line_visual_col(line_idx, col_start) as f32;
                let vx2 = if col_end > line_len_chars {
                    tab.buffer.line_visual_col(line_idx, line_len_chars) as f32 + 0.5
                } else {
                    tab.buffer.line_visual_col(line_idx, col_end) as f32
                };
                let sel_rect = Rect::from_min_max(
                    Pos2::new(text_origin_x + vx1 * char_width, y),
                    Pos2::new(text_origin_x + vx2 * char_width, y + line_height),
                );
                code_painter.rect_filled(sel_rect, 0.0, palette().editor_selection);
            }
        }

        let line_start_char = tab.buffer.line_col_to_char(line_idx, 0);
        let line_end_char = line_start_char + line_len_chars;
        while match_cursor < find_matches.len() && find_matches[match_cursor].end_char <= line_start_char
        {
            match_cursor += 1;
        }
        let mut scan_idx = match_cursor;
        while scan_idx < find_matches.len() {
            let m = find_matches[scan_idx];
            if m.start_char >= visible_end_char || m.start_char >= line_end_char {
                break;
            }
            if m.end_char > line_start_char {
                let c_start = m.start_char.saturating_sub(line_start_char);
                let c_end = (m.end_char - line_start_char).min(line_len_chars);
                if c_end > c_start {
                    let color = if active_match_index == Some(scan_idx) {
                        palette().search_match_selected_bg
                    } else {
                        palette().search_match_bg
                    };
                    if word_wrap && let Some(ref galley) = code_galley {
                        let exp_s = raw_col_to_expanded_col(&tab.buffer, line_idx, c_start, tab_size);
                        let exp_e = raw_col_to_expanded_col(&tab.buffer, line_idx, c_end, tab_size);
                        paint_wrapped_range(
                            &code_painter,
                            galley,
                            &WrappedRangePaintSpec {
                                origin: Pos2::new(text_origin_x, text_y),
                                start_exp: exp_s,
                                end_exp: exp_e,
                                extend_eol: false,
                                char_width,
                                color,
                                radius: CornerRadius::same(CORNER_RADIUS_SM),
                            },
                        );
                    } else {
                        let vx1 = tab.buffer.line_visual_col(line_idx, c_start) as f32;
                        let vx2 = tab.buffer.line_visual_col(line_idx, c_end) as f32;
                        let match_rect = Rect::from_min_max(
                            Pos2::new(text_origin_x + vx1 * char_width, y),
                            Pos2::new(text_origin_x + vx2 * char_width, y + line_height),
                        );
                        code_painter.rect_filled(
                            match_rect,
                            CornerRadius::same(CORNER_RADIUS_SM),
                            color,
                        );
                    }
                }
            }
            scan_idx += 1;
        }

        if let Some(((bl1, bc1), (bl2, bc2))) = bracket_positions {
            for (bl, bc) in [(bl1, bc1), (bl2, bc2)] {
                if bl == line_idx {
                    if word_wrap && let Some(ref galley) = code_galley {
                        let exp_s = raw_col_to_expanded_col(&tab.buffer, line_idx, bc, tab_size);
                        let c_rect = galley.pos_from_cursor(CCursor::new(exp_s));
                        let b_rect = Rect::from_min_size(
                            Pos2::new(text_origin_x + c_rect.left(), text_y + c_rect.top()),
                            Vec2::new(char_width, c_rect.height().max(line_height)),
                        );
                        code_painter.rect_filled(b_rect, 0.0, palette().bracket_match_bg);
                    } else {
                        let vx1 = tab.buffer.line_visual_col(line_idx, bc) as f32;
                        let b_rect = Rect::from_min_size(
                            Pos2::new(text_origin_x + vx1 * char_width, y),
                            Vec2::new(char_width, line_height),
                        );
                        code_painter.rect_filled(b_rect, 0.0, palette().bracket_match_bg);
                    }
                }
            }
        }

        if let Some(ref galley) = code_galley {
            code_painter.galley(
                Pos2::new(text_origin_x, text_y),
                Arc::clone(galley),
                palette().text_primary,
            );
        }

        if any_caret_on_screen && blink_on {
            for &(cur_line, cur_col) in &all_cursor_lc {
                if cur_line != line_idx {
                    continue;
                }
                let (caret_x, caret_top, caret_bottom) =
                    if word_wrap && let Some(ref galley) = code_galley {
                        let exp_col = raw_col_to_expanded_col(&tab.buffer, line_idx, cur_col, tab_size);
                        let c_rect = galley.pos_from_cursor(CCursor::new(exp_col));
                        (
                            text_origin_x + c_rect.left(),
                            text_y + c_rect.top() + 1.0,
                            text_y + c_rect.top() + c_rect.height().max(line_height) - 1.0,
                        )
                    } else {
                        let cursor_vx = tab.buffer.line_visual_col(line_idx, cur_col) as f32;
                        (
                            text_origin_x + cursor_vx * char_width,
                            y + 1.0,
                            y + line_height - 1.0,
                        )
                    };
                code_painter.line_segment(
                    [
                        Pos2::new(caret_x, caret_top),
                        Pos2::new(caret_x, caret_bottom),
                    ],
                    Stroke::new(STROKE_WIDTH_THICK, palette().text_bright),
                );
            }
        }
        if any_caret_on_screen && is_cursor_line && agent_caret_state == AgentCaretState::Solid {
            last_activity = now;
            ui.ctx().data_mut(|d| d.insert_temp(activity_id, last_activity));
        }

        next_y += visual_line_h;
    }

    draw_scrollbars(ui, code_rect, scroll_metrics, tab_index, modal_blocked, state);
}

fn handle_text_input(
    buffer: &mut EditorBuffer,
    language: LanguageId,
    clean: &str,
    auto_close_pairs: bool,
) {
    let single_char = if clean.chars().count() == 1 {
        clean.chars().next()
    } else {
        None
    };

    if auto_close_pairs && let Some(ch) = single_char {
        let prev = buffer.prev_char();
        let next = buffer.next_char();
        if pairs::should_skip_closing(ch, prev, next, language) && buffer.skip_closing_char(ch) {
            return;
        }
        if buffer.selection_range().is_some()
            && let Some(close) = pairs::closing_pair_for(ch, language)
        {
            buffer.insert_pair(ch, close);
            return;
        }
        if buffer.selection_range().is_none()
            && pairs::should_auto_close_pair(ch, prev, next, language)
            && let Some(close) = pairs::closing_pair_for(ch, language)
        {
            buffer.insert_pair(ch, close);
            return;
        }
        if ch == '>' && buffer.selection_range().is_none() {
            buffer.insert_text(">");
            let (_, prefix) = buffer.current_line_prefix_at_cursor();
            let suffix = buffer.current_line_suffix_at_cursor();
            if let Some(close_tag) = pairs::auto_close_tag_for_prefix(&prefix, &suffix, language) {
                let cursor_inside = buffer.cursor_char();
                buffer.insert_text(&close_tag);
                buffer.set_cursor(cursor_inside, false);
                return;
            }
            return;
        }
    }

    buffer.insert_text(clean);
}

fn handle_enter_key(buffer: &mut EditorBuffer, language: LanguageId) {
    if buffer.selection_range().is_none() {
        let prev = buffer.prev_char();
        let next = buffer.next_char();
        let (_, prefix) = buffer.current_line_prefix_at_cursor();
        let suffix = buffer.current_line_suffix_at_cursor();
        if pairs::should_split_pair_on_enter(prev, next, &prefix, &suffix, language) {
            buffer.insert_newline_split_pair();
            return;
        }
    }
    buffer.insert_newline_with_indent();
}

fn handle_backspace_key(buffer: &mut EditorBuffer, language: LanguageId, word: bool) {
    if !word && buffer.selection_range().is_none() {
        let prev = buffer.prev_char();
        let next = buffer.next_char();
        if pairs::is_empty_pair(prev, next, language) {
            buffer.backspace_pair();
            return;
        }
    }
    buffer.backspace_with_tab_stops(word);
}

#[derive(Clone, Copy)]
struct ScrollMetrics {
    content_width: f32,
    content_height: f32,
    max_x: f32,
    max_y: f32,
}

#[derive(Clone, Copy)]
enum ScrollbarAxis {
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy)]
struct ScrollbarAxisSpec {
    axis: ScrollbarAxis,
    track_rect: Rect,
    hit_rect: Rect,
    viewport_len: f32,
    content_len: f32,
    max_scroll: f32,
}

fn compute_scroll_bounds(
    code_rect: Rect,
    line_count: usize,
    max_line_cols: usize,
    char_width: f32,
    line_height: f32,
) -> ScrollMetrics {
    let content_height = line_count as f32 * line_height;
    let content_width = max_line_cols as f32 * char_width + SPACING_LG * 2.0;
    let max_y = (content_height - code_rect.height() * 0.5).max(0.0);
    let max_x = (content_width - code_rect.width()).max(0.0);
    ScrollMetrics {
        content_width,
        content_height,
        max_x,
        max_y,
    }
}

fn compute_scrollbar_tracks(code_rect: Rect, metrics: ScrollMetrics) -> (Option<Rect>, Option<Rect>) {
    let has_v = metrics.max_y > 0.0 && metrics.content_height > code_rect.height();
    let has_h = metrics.max_x > 0.0 && metrics.content_width > code_rect.width();
    let corner_reserve = SCROLLBAR_WIDTH + SPACING_XS;
    let v_reserve = if has_h { corner_reserve } else { 0.0 };
    let h_reserve = if has_v { corner_reserve } else { 0.0 };

    let v_track = has_v.then(|| {
        Rect::from_min_max(
            Pos2::new(
                code_rect.right() - SCROLLBAR_WIDTH - SPACING_XS,
                code_rect.top() + SPACING_XS,
            ),
            Pos2::new(
                code_rect.right() - SPACING_XS,
                code_rect.bottom() - SPACING_XS - v_reserve,
            ),
        )
    });
    let h_track = has_h.then(|| {
        Rect::from_min_max(
            Pos2::new(
                code_rect.left() + SPACING_XS,
                code_rect.bottom() - SCROLLBAR_WIDTH - SPACING_XS,
            ),
            Pos2::new(
                code_rect.right() - SPACING_XS - h_reserve,
                code_rect.bottom() - SPACING_XS,
            ),
        )
    });
    (v_track, h_track)
}

fn scrollbar_hit_rect(axis: ScrollbarAxis, track_rect: Rect, code_rect: Rect) -> Rect {
    match axis {
        ScrollbarAxis::Vertical => Rect::from_min_max(
            Pos2::new(
                (track_rect.left() - SPACING_XS).max(code_rect.left()),
                track_rect.top(),
            ),
            Pos2::new(code_rect.right(), track_rect.bottom()),
        ),
        ScrollbarAxis::Horizontal => Rect::from_min_max(
            Pos2::new(
                track_rect.left(),
                (track_rect.top() - SPACING_XS).max(code_rect.top()),
            ),
            Pos2::new(track_rect.right(), code_rect.bottom()),
        ),
    }
}

fn draw_scrollbars(
    ui: &mut egui::Ui,
    code_rect: Rect,
    metrics: ScrollMetrics,
    tab_index: usize,
    modal_blocked: bool,
    state: &mut WorkspaceState,
) {
    let (v_track, h_track) = compute_scrollbar_tracks(code_rect, metrics);
    let Some(tab) = state.tabs.tabs.get_mut(tab_index) else {
        return;
    };

    if let Some(track_rect) = v_track {
        draw_scrollbar_axis(
            ui,
            ScrollbarAxisSpec {
                axis: ScrollbarAxis::Vertical,
                track_rect,
                hit_rect: scrollbar_hit_rect(ScrollbarAxis::Vertical, track_rect, code_rect),
                viewport_len: code_rect.height(),
                content_len: metrics.content_height,
                max_scroll: metrics.max_y,
            },
            &tab.id,
            modal_blocked,
            &mut tab.scroll,
        );
    }
    if let Some(track_rect) = h_track {
        draw_scrollbar_axis(
            ui,
            ScrollbarAxisSpec {
                axis: ScrollbarAxis::Horizontal,
                track_rect,
                hit_rect: scrollbar_hit_rect(ScrollbarAxis::Horizontal, track_rect, code_rect),
                viewport_len: code_rect.width(),
                content_len: metrics.content_width,
                max_scroll: metrics.max_x,
            },
            &tab.id,
            modal_blocked,
            &mut tab.scroll,
        );
    }
}

fn draw_scrollbar_axis(
    ui: &mut egui::Ui,
    spec: ScrollbarAxisSpec,
    tab_id: &str,
    modal_blocked: bool,
    scroll: &mut SmoothScroll2D,
) {
    let track_rect = spec.track_rect;
    let (track_start, track_len, current_pos, salt, fade_salt) = match spec.axis {
        ScrollbarAxis::Vertical => (
            track_rect.top(),
            track_rect.height(),
            scroll.current_y,
            "code_v_scrollbar",
            "code_v_scrollbar_fade",
        ),
        ScrollbarAxis::Horizontal => (
            track_rect.left(),
            track_rect.width(),
            scroll.current_x,
            "code_h_scrollbar",
            "code_h_scrollbar_fade",
        ),
    };
    if track_len <= 0.0 || spec.max_scroll <= 0.0 || spec.content_len <= spec.viewport_len {
        return;
    }

    let visible_ratio = (spec.viewport_len / spec.content_len).clamp(SCROLLBAR_MIN_VISIBLE_RATIO, 1.0);
    let thumb_len =
        (track_len * visible_ratio).min(track_len).max(SCROLLBAR_HANDLE_MIN_LENGTH.min(track_len));
    let travel = (track_len - thumb_len).max(1.0);
    let (thumb_start, _) = scrollbar_thumb_rect(
        spec.axis,
        track_rect,
        track_start,
        thumb_len,
        travel,
        current_pos,
        spec.max_scroll,
    );

    let sense = if modal_blocked {
        Sense::hover()
    } else {
        Sense::drag()
    };
    let sb_resp = ui.interact(spec.hit_rect, ui.scope_id().with(salt).with(tab_id), sense);
    let grab_offset_id = ui.make_persistent_id((salt, tab_id, "grab_offset"));
    if modal_blocked {
        ui.data_mut(|d| d.remove::<f32>(grab_offset_id));
    } else if sb_resp.drag_started_by(PointerButton::Primary)
        && let Some(pointer) = sb_resp.interact_pointer_pos()
    {
        let pointer_axis = scrollbar_pointer_axis(spec.axis, pointer);
        let thumb_axis_hit =
            pointer_axis >= thumb_start - 1.0 && pointer_axis <= thumb_start + thumb_len + 1.0;
        if thumb_axis_hit {
            let offset = (pointer_axis - thumb_start).clamp(0.0, thumb_len);
            ui.data_mut(|d| d.insert_temp(grab_offset_id, offset));
            scroll.touch_activity();
        } else {
            let offset = thumb_len * 0.5;
            ui.data_mut(|d| d.insert_temp(grab_offset_id, offset));
            apply_scrollbar_drag(
                spec.axis,
                scroll,
                pointer_axis,
                offset,
                track_start,
                travel,
                spec.max_scroll,
            );
        }
    } else if sb_resp.dragged_by(PointerButton::Primary)
        && let Some(pointer) = sb_resp.interact_pointer_pos()
    {
        let offset = ui
            .data(|d| d.get_temp::<f32>(grab_offset_id))
            .unwrap_or(thumb_len * 0.5);
        let pointer_axis = scrollbar_pointer_axis(spec.axis, pointer);
        apply_scrollbar_drag(
            spec.axis,
            scroll,
            pointer_axis,
            offset,
            track_start,
            travel,
            spec.max_scroll,
        );
    } else if sb_resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<f32>(grab_offset_id));
    }

    let updated_pos = match spec.axis {
        ScrollbarAxis::Vertical => scroll.current_y,
        ScrollbarAxis::Horizontal => scroll.current_x,
    };
    let (_, rendered_thumb_rect) = scrollbar_thumb_rect(
        spec.axis,
        track_rect,
        track_start,
        thumb_len,
        travel,
        updated_pos,
        spec.max_scroll,
    );

    let sb_active = sb_resp.hovered() || sb_resp.dragged();
    if sb_active {
        scroll.touch_activity();
    }
    let sb_fade_id = ui.make_persistent_id((fade_salt, tab_id));
    let fade = idle_fade_opacity(ui.ctx(), sb_fade_id, scroll.last_activity, sb_active);
    if fade > 0.0 {
        let thumb_color = if sb_active {
            palette().scrollbar_thumb_hover
        } else {
            palette().scrollbar_thumb
        }
        .gamma_multiply(fade);
        ui.painter().rect_filled(
            rendered_thumb_rect,
            CornerRadius::same(CORNER_RADIUS_SM),
            thumb_color,
        );
    }
}

fn scrollbar_pointer_axis(axis: ScrollbarAxis, pointer: Pos2) -> f32 {
    match axis {
        ScrollbarAxis::Vertical => pointer.y,
        ScrollbarAxis::Horizontal => pointer.x,
    }
}

fn scrollbar_thumb_rect(
    axis: ScrollbarAxis,
    track_rect: Rect,
    track_start: f32,
    thumb_len: f32,
    travel: f32,
    scroll_pos: f32,
    max_scroll: f32,
) -> (f32, Rect) {
    let scroll_ratio = (scroll_pos / max_scroll).clamp(0.0, 1.0);
    let thumb_start = track_start + travel * scroll_ratio;
    let rect = match axis {
        ScrollbarAxis::Vertical => Rect::from_min_size(
            Pos2::new(track_rect.left(), thumb_start),
            Vec2::new(SCROLLBAR_WIDTH, thumb_len),
        ),
        ScrollbarAxis::Horizontal => Rect::from_min_size(
            Pos2::new(thumb_start, track_rect.top()),
            Vec2::new(thumb_len, SCROLLBAR_WIDTH),
        ),
    };
    (thumb_start, rect)
}

fn apply_scrollbar_drag(
    axis: ScrollbarAxis,
    scroll: &mut SmoothScroll2D,
    pointer_axis: f32,
    grab_offset: f32,
    track_start: f32,
    travel: f32,
    max_scroll: f32,
) {
    let ratio = ((pointer_axis - grab_offset - track_start) / travel).clamp(0.0, 1.0);
    let target = ratio * max_scroll;
    match axis {
        ScrollbarAxis::Vertical => {
            scroll.set_immediate(scroll.current_x, target, f32::MAX, max_scroll);
        }
        ScrollbarAxis::Horizontal => {
            scroll.set_immediate(target, scroll.current_y, max_scroll, f32::MAX);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragSelectionMode {
    Char,
    Word {
        anchor_start: usize,
        anchor_end: usize,
    },
    Line {
        anchor_line: usize,
    },
}

#[derive(Clone, Copy)]
struct ClickSelectionState {
    last_click_time: f64,
    last_click_pos: Pos2,
    click_count: u8,
    drag_mode: DragSelectionMode,
}

impl Default for ClickSelectionState {
    fn default() -> Self {
        Self {
            last_click_time: f64::NEG_INFINITY,
            last_click_pos: Pos2::ZERO,
            click_count: 0,
            drag_mode: DragSelectionMode::Char,
        }
    }
}

fn next_click_count(state: &ClickSelectionState, now: f64, pos: Pos2) -> u8 {
    let within_time =
        now >= state.last_click_time && (now - state.last_click_time) <= MULTI_CLICK_TIMEOUT_SEC;
    let within_dist = pos.distance(state.last_click_pos) <= MULTI_CLICK_DISTANCE_PX;
    if within_time && within_dist {
        (state.click_count % 3) + 1
    } else {
        1
    }
}

fn extend_word_selection(
    buffer: &mut EditorBuffer,
    anchor_start: usize,
    anchor_end: usize,
    drag_char: usize,
) {
    let (cur_start, cur_end) = buffer.word_bounds_at(drag_char).unwrap_or_else(|| {
        let clamped = drag_char.min(buffer.len_chars());
        (clamped, clamped)
    });
    if cur_end <= anchor_start {
        buffer.select_range(anchor_end, cur_start);
    } else if cur_start >= anchor_end {
        buffer.select_range(anchor_start, cur_end);
    } else {
        buffer.select_range(anchor_start, anchor_end);
    }
}

#[derive(Clone, Copy)]
struct TextHitGrid {
    code_rect: Rect,
    scroll_x: f32,
    scroll_y: f32,
    line_height: f32,
    char_width: f32,
}

impl TextHitGrid {
    fn line_at(&self, pos_y: f32, top: f32, line_count: usize) -> usize {
        let line = ((pos_y - top + self.scroll_y) / self.line_height)
            .floor()
            .max(0.0) as usize;
        line.min(line_count.saturating_sub(1))
    }

    fn char_at(&self, buffer: &EditorBuffer, pos: Pos2, floor_glyph: bool) -> usize {
        let clamped_line = self.line_at(pos.y, self.code_rect.top(), buffer.line_count());
        let rel_x = (pos.x - (self.code_rect.left() + SPACING_SM - self.scroll_x)).max(0.0);
        let visual_col = rel_x / self.char_width;
        let char_col = buffer.line_char_col_at_visual(clamped_line, visual_col, floor_glyph);
        buffer.line_col_to_char(clamped_line, char_col)
    }
}

fn ensure_cursor_visible(
    scroll: &mut SmoothScroll2D,
    buffer: &EditorBuffer,
    code_rect: Rect,
    line_height: f32,
    char_width: f32,
    max_scroll_x: f32,
    max_scroll_y: f32,
) {
    let (line, col) = buffer.cursor_line_col();
    let visual_col = buffer.line_visual_col(line, col) as f32;

    let cursor_top = line as f32 * line_height;
    let cursor_bottom = cursor_top + line_height;
    if cursor_top < scroll.target_y {
        scroll.target_y = cursor_top.clamp(0.0, max_scroll_y);
    } else if cursor_bottom > scroll.target_y + code_rect.height() {
        scroll.target_y = (cursor_bottom - code_rect.height()).clamp(0.0, max_scroll_y);
    }

    let cursor_x = visual_col * char_width;
    let margin = char_width * 4.0;
    if cursor_x < scroll.target_x + margin {
        scroll.target_x = (cursor_x - margin).clamp(0.0, max_scroll_x);
    } else if cursor_x + margin > scroll.target_x + code_rect.width() {
        scroll.target_x = (cursor_x + margin - code_rect.width()).clamp(0.0, max_scroll_x);
    }
}

fn expand_tabs_into<'a>(slice: &'a str, indent_unit: &str, scratch: &'a mut String) -> &'a str {
    if !slice.contains('\t') {
        return slice;
    }
    scratch.clear();
    for (idx, part) in slice.split('\t').enumerate() {
        if idx > 0 {
            scratch.push_str(indent_unit);
        }
        scratch.push_str(part);
    }
    scratch.as_str()
}

fn build_line_layout_job(
    line_raw: &str,
    spans: &[HighlightSpan],
    font: &FontId,
    indent_unit: &str,
    tab_scratch: &mut String,
    wrap_max_width: Option<f32>,
) -> LayoutJob {
    let mut job = LayoutJob::default();

    if spans.is_empty() {
        let format = TextFormat::simple(font.clone(), palette().text_primary);
        job.append(expand_tabs_into(line_raw, indent_unit, tab_scratch), 0.0, format);
        job.halign = Align::LEFT;
        if let Some(max_w) = wrap_max_width {
            job.wrap.max_width = max_w;
        }
        return job;
    }

    let has_tabs = line_raw.contains('\t');
    for span in spans {
        let start = span.start_byte.min(line_raw.len());
        let end = span.end_byte.min(line_raw.len());
        if start >= end {
            continue;
        }
        if let Some(slice) = line_raw.get(start..end) {
            let format = TextFormat::simple(font.clone(), span.color);
            if has_tabs {
                job.append(expand_tabs_into(slice, indent_unit, tab_scratch), 0.0, format);
            } else {
                job.append(slice, 0.0, format);
            }
        }
    }

    job.halign = Align::LEFT;
    if let Some(max_w) = wrap_max_width {
        job.wrap.max_width = max_w;
    }
    job
}

fn get_or_build_code_galley(
    ui: &egui::Ui,
    tab: &mut OpenTab,
    highlighter: &SyntaxHighlighter,
    line_idx: usize,
    font: &FontId,
    indent_unit: &str,
    wrap_max_width: Option<f32>,
) -> Arc<Galley> {
    if let Some(cached) = tab.galley_cache.code_galley(line_idx) {
        return Arc::clone(cached);
    }
    let OpenTab {
        buffer,
        highlight_cache,
        galley_cache,
        ..
    } = tab;
    buffer.append_line_text_to(line_idx, &mut galley_cache.scratch_line);
    let spans = highlighter.line_spans(highlight_cache, line_idx);
    let job = build_line_layout_job(
        &galley_cache.scratch_line,
        spans,
        font,
        indent_unit,
        &mut galley_cache.scratch_tab_expanded,
        wrap_max_width,
    );
    let created = ui.fonts_mut(|f| f.layout_job(job));
    galley_cache.store_code_galley(line_idx, Arc::clone(&created));
    created
}

fn raw_col_to_expanded_col(
    buffer: &EditorBuffer,
    line_idx: usize,
    raw_col: usize,
    tab_size: usize,
) -> usize {
    if line_idx >= buffer.line_count() {
        return 0;
    }
    let mut expanded = 0usize;
    for (idx, ch) in buffer.rope().line(line_idx).chars().enumerate() {
        if idx >= raw_col || ch == '\n' || ch == '\r' {
            break;
        }
        expanded += if ch == '\t' { tab_size } else { 1 };
    }
    expanded
}

fn expanded_col_to_raw_col(
    buffer: &EditorBuffer,
    line_idx: usize,
    expanded_col: usize,
    tab_size: usize,
) -> usize {
    if line_idx >= buffer.line_count() {
        return 0;
    }
    let mut expanded = 0usize;
    let mut raw = 0usize;
    for ch in buffer.rope().line(line_idx).chars() {
        if ch == '\n' || ch == '\r' {
            break;
        }
        let step = if ch == '\t' { tab_size } else { 1 };
        if expanded + step > expanded_col {
            break;
        }
        expanded += step;
        raw += 1;
    }
    raw
}

fn estimated_wrapped_line_height(
    tab: &OpenTab,
    line_idx: usize,
    line_height: f32,
    wrap_cols: usize,
    tab_size: usize,
) -> f32 {
    if let Some(galley) = tab.galley_cache.code_galley(line_idx) {
        return galley.size().y.max(line_height);
    }
    let len = tab.buffer.line_visible_len(line_idx);
    if len == 0 {
        return line_height;
    }
    let expanded = raw_col_to_expanded_col(&tab.buffer, line_idx, len, tab_size);
    let rows = expanded.div_ceil(wrap_cols.max(1)).max(1);
    rows as f32 * line_height
}

fn total_wrapped_height(
    tab: &OpenTab,
    line_count: usize,
    line_height: f32,
    wrap_cols: usize,
    tab_size: usize,
) -> f32 {
    let mut total = 0.0_f32;
    for line_idx in 0..line_count {
        total += estimated_wrapped_line_height(tab, line_idx, line_height, wrap_cols, tab_size);
    }
    total
}

fn compute_wrapped_scroll_bounds(code_rect: Rect, content_height: f32) -> ScrollMetrics {
    let max_y = (content_height - code_rect.height() * 0.5).max(0.0);
    ScrollMetrics {
        content_width: code_rect.width(),
        content_height,
        max_x: 0.0,
        max_y,
    }
}

fn line_at_wrapped_y(
    tab: &OpenTab,
    target_y: f32,
    line_count: usize,
    line_height: f32,
    wrap_cols: usize,
    tab_size: usize,
) -> usize {
    if line_count == 0 || target_y <= 0.0 {
        return 0;
    }
    let mut acc = 0.0_f32;
    for line_idx in 0..line_count {
        let h = estimated_wrapped_line_height(tab, line_idx, line_height, wrap_cols, tab_size);
        acc += h;
        if target_y < acc {
            return line_idx;
        }
    }
    line_count - 1
}

fn line_top_wrapped_y(
    tab: &OpenTab,
    target_line: usize,
    line_height: f32,
    wrap_cols: usize,
    tab_size: usize,
) -> f32 {
    let mut acc = 0.0_f32;
    for line_idx in 0..target_line {
        acc += estimated_wrapped_line_height(tab, line_idx, line_height, wrap_cols, tab_size);
    }
    acc
}

fn visible_wrapped_range(
    tab: &OpenTab,
    line_count: usize,
    scroll_y: f32,
    viewport_h: f32,
    line_height: f32,
    wrap_cols: usize,
    tab_size: usize,
) -> (usize, usize, f32) {
    let bottom_y = scroll_y + viewport_h;
    let mut acc = 0.0_f32;
    let mut first = line_count;
    let mut first_y = 0.0_f32;
    let mut last = 0usize;
    for line_idx in 0..line_count {
        let h = estimated_wrapped_line_height(tab, line_idx, line_height, wrap_cols, tab_size);
        if first == line_count && acc + h > scroll_y {
            first = line_idx;
            first_y = acc;
        }
        acc += h;
        if first < line_count {
            last = line_idx + 1;
            if acc >= bottom_y {
                break;
            }
        }
    }
    if first == line_count {
        let fallback = line_count.saturating_sub(1);
        return (fallback, line_count, acc);
    }
    (first, last.max(first + 1).min(line_count), first_y)
}

struct WrappedRangePaintSpec {
    origin: Pos2,
    start_exp: usize,
    end_exp: usize,
    extend_eol: bool,
    char_width: f32,
    color: egui::Color32,
    radius: CornerRadius,
}

fn paint_wrapped_range(
    painter: &egui::Painter,
    galley: &Galley,
    spec: &WrappedRangePaintSpec,
) {
    let total_rows = galley.rows.len();
    let mut row_start = 0usize;
    for (row_idx, placed) in galley.rows.iter().enumerate() {
        let row_len: usize = placed.row.char_count_excluding_newline().into();
        let row_end = row_start + row_len;
        let seg_start = spec.start_exp.max(row_start);
        let seg_end = spec.end_exp.min(row_end);
        let include_eol = spec.extend_eol && row_idx + 1 == total_rows;
        if seg_end > seg_start || include_eol {
            let local_start = seg_start.saturating_sub(row_start);
            let local_end = seg_end.saturating_sub(row_start);
            let x1 = spec.origin.x + placed.pos.x + placed.row.x_offset(CharIndex(local_start));
            let x2 = spec.origin.x
                + placed.pos.x
                + placed.row.x_offset(CharIndex(local_end))
                + if include_eol {
                    spec.char_width * 0.5
                } else {
                    0.0
                };
            let rect = Rect::from_min_max(
                Pos2::new(x1, spec.origin.y + placed.pos.y),
                Pos2::new(x2.max(x1), spec.origin.y + placed.pos.y + placed.size.y),
            );
            painter.rect_filled(rect, spec.radius, spec.color);
        }
        row_start = row_end;
    }
}
