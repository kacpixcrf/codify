use crate::constants::agent::{
    TYPING_ARROW_HOLD_MIN_STEPS, TYPING_ARROW_LOOKBACK_LINES, TYPING_ARROW_LOOKBACK_MAX_CHARS,
    TYPING_ARROW_OVERSHOOT_MAX_STEPS, TYPING_MAX_PENDING_DELAYED_FIXES,
    TYPING_PROB_ARROW_OVERSHOOT, TYPING_PROB_DELAYED_ARROW_FIX, TYPING_REACTION_MAX_MS,
    TYPING_REACTION_MIN_MS,
};
use crate::editor::agent_typing::auto_pairs::VirtualEditor;
use crate::editor::agent_typing::cadence::CadenceModel;
use crate::editor::agent_typing::rng::TypingRng;
use crate::editor::agent_typing::scheduler::{TypingOp, TypingStep};
use crate::editor::buffer::CursorMove;

#[derive(Debug, Clone)]
pub struct DelayedFix {
    pub line: usize,
    pub col: usize,
    pub expected: char,
    pub wrong: char,
}

pub fn can_queue_delayed_fix(
    pending: &[DelayedFix],
    enabled: bool,
    rng: &mut TypingRng,
) -> bool {
    enabled
        && pending.len() < TYPING_MAX_PENDING_DELAYED_FIXES
        && rng.chance(TYPING_PROB_DELAYED_ARROW_FIX)
}

pub fn emit_delayed_fixes(
    pending: &mut Vec<DelayedFix>,
    editor: &mut VirtualEditor,
    steps: &mut Vec<TypingStep>,
    cadence: &CadenceModel,
    rng: &mut TypingRng,
    force_all: bool,
) {
    let mut remaining = Vec::new();
    let queued = std::mem::take(pending);

    for fix in queued {
        let line_diff = editor.line.saturating_sub(fix.line);
        let reachable = line_diff <= TYPING_ARROW_LOOKBACK_LINES;
        let same_line_distance = if line_diff == 0 {
            editor.col.saturating_sub(fix.col)
        } else {
            0
        };
        let close_enough = line_diff > 0 || same_line_distance <= TYPING_ARROW_LOOKBACK_MAX_CHARS;
        let char_matches = editor.char_at(fix.line, fix.col) == Some(fix.wrong);

        if !char_matches {
            continue;
        }
        if !force_all && !(reachable && close_enough) {
            remaining.push(fix);
            continue;
        }

        let origin_line = editor.line;
        let origin_col = editor.col;

        push_vertical_run(editor, steps, fix.line, cadence, rng);
        let target_col = (fix.col + 1).min(editor.line_len(fix.line));
        let moved_ok = push_horizontal_run(editor, steps, target_col, cadence, rng, true);

        if moved_ok && editor.line == fix.line && editor.col == fix.col + 1 {
            let pause = rng.range_u64(TYPING_REACTION_MIN_MS, TYPING_REACTION_MAX_MS);
            if let Some(last_step) = steps.last_mut() {
                last_step.delay_ms = last_step.delay_ms.max(pause);
            }
            let retype_delay = cadence.retype_delay_ms(rng);
            editor.backspace(false);
            steps.push(TypingStep {
                op: TypingOp::Backspace { word: false },
                delay_ms: retype_delay,
            });
            editor.insert_char(fix.expected);
            steps.push(TypingStep {
                op: TypingOp::InsertChar(fix.expected),
                delay_ms: cadence.arrow_settle_delay_ms(rng),
            });
        }

        push_vertical_run(editor, steps, origin_line, cadence, rng);
        let target_origin_col = origin_col.min(editor.line_len(origin_line));
        let returned = push_horizontal_run(editor, steps, target_origin_col, cadence, rng, true);
        if returned
            && let Some(last_step) = steps.last_mut()
            && matches!(last_step.op, TypingOp::MoveCursor(_))
        {
            let settle = cadence.arrow_settle_delay_ms(rng);
            last_step.delay_ms = last_step.delay_ms.max(settle);
        }
    }

    *pending = remaining;
}

fn push_vertical_run(
    editor: &mut VirtualEditor,
    steps: &mut Vec<TypingStep>,
    target_line: usize,
    cadence: &CadenceModel,
    rng: &mut TypingRng,
) {
    let dist = editor.line.abs_diff(target_line);
    if dist == 0 {
        return;
    }
    let movement = if editor.line > target_line {
        CursorMove::Up
    } else {
        CursorMove::Down
    };
    let is_holding = dist >= TYPING_ARROW_HOLD_MIN_STEPS;
    for step_idx in 0..dist {
        if editor.line == target_line {
            break;
        }
        let delay_ms = cadence.arrow_step_delay_ms(is_holding, step_idx, rng);
        push_nav(editor, steps, movement, delay_ms);
    }
}

fn push_horizontal_run(
    editor: &mut VirtualEditor,
    steps: &mut Vec<TypingStep>,
    target_col: usize,
    cadence: &CadenceModel,
    rng: &mut TypingRng,
    allow_overshoot: bool,
) -> bool {
    let dist = editor.col.abs_diff(target_col);
    if dist == 0 {
        return true;
    }
    let moving_left = editor.col > target_col;
    let line_len = editor.line_len(editor.line);
    let overshoot_col = if allow_overshoot && dist >= 2 && rng.chance(TYPING_PROB_ARROW_OVERSHOOT) {
        let room = if moving_left {
            target_col
        } else {
            line_len.saturating_sub(target_col)
        };
        if room >= 1 {
            let extra = rng.range_usize(1, room.min(TYPING_ARROW_OVERSHOOT_MAX_STEPS));
            Some(if moving_left {
                target_col - extra
            } else {
                target_col + extra
            })
        } else {
            None
        }
    } else {
        None
    };

    if let Some(aim_col) = overshoot_col {
        let ok = move_cols_straight(editor, steps, aim_col, cadence, rng);
        if ok && editor.col == aim_col {
            if let Some(last_step) = steps.last_mut() {
                last_step.delay_ms = last_step.delay_ms.max(cadence.arrow_overshoot_pause_ms(rng));
            }
            return move_cols_straight(editor, steps, target_col, cadence, rng);
        }
        return ok && move_cols_straight(editor, steps, target_col, cadence, rng);
    }

    move_cols_straight(editor, steps, target_col, cadence, rng)
}

fn move_cols_straight(
    editor: &mut VirtualEditor,
    steps: &mut Vec<TypingStep>,
    target_col: usize,
    cadence: &CadenceModel,
    rng: &mut TypingRng,
) -> bool {
    let dist = editor.col.abs_diff(target_col);
    if dist == 0 {
        return true;
    }
    let movement = if editor.col > target_col {
        CursorMove::Left
    } else {
        CursorMove::Right
    };
    let is_holding = dist >= TYPING_ARROW_HOLD_MIN_STEPS;
    let mut step_idx = 0usize;
    while editor.col != target_col {
        let prev_col = editor.col;
        let delay_ms = cadence.arrow_step_delay_ms(is_holding, step_idx, rng);
        push_nav(editor, steps, movement, delay_ms);
        if editor.col == prev_col {
            return false;
        }
        step_idx += 1;
    }
    true
}

fn push_nav(
    editor: &mut VirtualEditor,
    steps: &mut Vec<TypingStep>,
    movement: CursorMove,
    delay_ms: u64,
) {
    editor.move_cursor(movement);
    steps.push(TypingStep {
        op: TypingOp::MoveCursor(movement),
        delay_ms,
    });
}
