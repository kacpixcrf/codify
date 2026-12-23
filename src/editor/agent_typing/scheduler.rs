use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::constants::agent::{
    TYPING_ARROW_HOLD_MIN_STEPS, TYPING_ARROW_OVERSHOOT_MAX_STEPS, TYPING_CPM_DEFAULT,
    TYPING_CPM_MAX, TYPING_CPM_MIN, TYPING_PROB_ARROW_OVERSHOOT, TYPING_PROB_BLOCK_THINK,
    TYPING_PROB_BURST_BACKSPACE, TYPING_PROB_NEWLINE_THINK,
    TYPING_PROB_SKIP_PAIR_WITH_RIGHT_ARROW, TYPING_STEP_DELAY_MAX_MS,
};
use crate::constants::animation::CARET_BLINK_INTERVAL_MS;
use crate::constants::editor::TAB_SIZE;
use crate::editor::agent_typing::auto_pairs::{
    VirtualEditor, auto_tag_after_gt, can_auto_close_at, can_skip_closing_at, can_split_pair_at,
    find_matching_multiline_closer, find_matching_multiline_tag_close, next_non_ws_idx_on_line,
    predicted_auto_indent, remaining_has_matching_closer_on_same_line,
    should_auto_pair_wrapping_opener,
};
use crate::editor::agent_typing::cadence::CadenceModel;
use crate::editor::agent_typing::human_errors::{
    ErrorPlan, maybe_plan_char_error, maybe_plan_var_hesitation,
};
use crate::editor::agent_typing::navigation::{
    DelayedFix, can_queue_delayed_fix, emit_delayed_fixes,
};
use crate::editor::agent_typing::rng::TypingRng;
use crate::editor::agent_typing::segments::{TextZone, classify_zones, is_word_char};
use crate::editor::buffer::{CursorMove, EditorBuffer};
use crate::editor::pairs::closing_pair_for;
use crate::models::agent::{AgentTypingConfig, TaskDifficulty};
use crate::models::editor::LanguageId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypingOp {
    InsertChar(char),
    InsertPair { open: char, close: char },
    SkipClosing(char),
    SplitPair,
    EnterWithIndent,
    Backspace { word: bool },
    MoveCursor(CursorMove),
    InsertTagClose(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypingStep {
    pub op: TypingOp,
    pub delay_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypingPlanMeta {
    pub tab_id: String,
    pub model_used: String,
    pub fallback_from: Option<String>,
    pub difficulty: TaskDifficulty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypingTickOutcome {
    Idle { next_wait: Duration },
    Paused,
    Progressed { next_wait: Duration },
    CursorRecovered { next_wait: Duration },
    Completed(TypingPlanMeta),
    CancelledByUserEdit,
}

#[derive(Debug, Default)]
struct CursorRecoveryState {
    active: bool,
    holding: bool,
    run_len: usize,
    last_dir: Option<CursorMove>,
    overshoot_decided: bool,
    overshoot_target_char: Option<usize>,
}

#[derive(Debug)]
pub struct TypingSession {
    steps: VecDeque<TypingStep>,
    next_step_at: Instant,
    last_step_at: Instant,
    current_wait_duration: Duration,
    remaining_wait: Duration,
    paused: bool,
    expected_revision: u64,
    expected_cursor_char: usize,
    recovery: CursorRecoveryState,
    speed_cpm: u32,
    cadence: CadenceModel,
    rng: TypingRng,
    meta: TypingPlanMeta,
}

impl TypingSession {
    pub fn start(
        buffer: &mut EditorBuffer,
        insert_at: usize,
        text: &str,
        language: LanguageId,
        config: &AgentTypingConfig,
        auto_close_pairs: bool,
        meta: TypingPlanMeta,
    ) -> Self {
        buffer.set_cursor(insert_at, false);
        let (_, line_prefix) = buffer.current_line_prefix_at_cursor();
        let line_suffix = buffer.current_line_suffix_at_cursor();
        let mut rng = TypingRng::from_clock();
        let context = TypingPlanContext {
            line_prefix: &line_prefix,
            line_suffix: &line_suffix,
            tab_size: buffer.tab_size(),
            auto_close_pairs,
        };
        let speed_cpm = config.speed_cpm.clamp(TYPING_CPM_MIN, TYPING_CPM_MAX);
        let base_config = AgentTypingConfig {
            enabled: config.enabled,
            speed_cpm: TYPING_CPM_DEFAULT,
            allow_typos: config.allow_typos,
            arrow_corrections: config.arrow_corrections,
        };
        let steps = build_typing_plan_with_rng(
            context,
            text,
            language,
            &base_config,
            TypingRng::from_clock(),
        );
        let cadence = CadenceModel::new(speed_cpm, &mut rng);
        let now = Instant::now();
        Self {
            steps: VecDeque::from(steps),
            next_step_at: now,
            last_step_at: now,
            current_wait_duration: Duration::ZERO,
            remaining_wait: Duration::ZERO,
            paused: false,
            expected_revision: buffer.revision(),
            expected_cursor_char: buffer.cursor_char(),
            recovery: CursorRecoveryState::default(),
            speed_cpm,
            cadence,
            rng,
            meta,
        }
    }

    pub fn set_speed_cpm(&mut self, speed_cpm: u32, now: Instant) -> bool {
        let clamped = speed_cpm.clamp(TYPING_CPM_MIN, TYPING_CPM_MAX);
        if clamped == self.speed_cpm {
            return false;
        }
        let ratio = self.speed_cpm as f64 / clamped as f64;
        self.speed_cpm = clamped;
        self.cadence.set_speed_cpm(clamped);
        self.current_wait_duration = scale_duration(self.current_wait_duration, ratio);
        if self.paused {
            self.remaining_wait = scale_duration(self.remaining_wait, ratio);
        } else {
            let remaining = self.next_step_at.saturating_duration_since(now);
            self.next_step_at = now + scale_duration(remaining, ratio);
        }
        true
    }

    pub fn tab_id(&self) -> &str {
        &self.meta.tab_id
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn expected_cursor_char(&self) -> usize {
        self.expected_cursor_char
    }

    pub fn toggle_pause(&mut self, now: Instant) -> bool {
        if self.paused {
            self.paused = false;
            self.last_step_at = now;
            self.current_wait_duration = self.remaining_wait;
            self.next_step_at = now + self.remaining_wait;
            self.remaining_wait = Duration::ZERO;
            false
        } else {
            self.paused = true;
            self.remaining_wait = self.next_step_at.saturating_duration_since(now);
            true
        }
    }

    pub fn is_thinking_pause(&self) -> bool {
        !self.paused
            && self.current_wait_duration
                >= Duration::from_millis(self.cadence.blink_pause_threshold_ms())
    }

    pub fn caret_blink_on(&self, now: Instant) -> bool {
        if !self.is_thinking_pause() {
            return true;
        }
        let elapsed_ms = now.saturating_duration_since(self.last_step_at).as_millis() as u64;
        (elapsed_ms / CARET_BLINK_INTERVAL_MS).is_multiple_of(2)
    }

    pub fn next_caret_blink_wait(&self, now: Instant) -> Option<Duration> {
        if !self.is_thinking_pause() {
            return None;
        }
        let elapsed_ms = now.saturating_duration_since(self.last_step_at).as_millis() as u64;
        let remainder = CARET_BLINK_INTERVAL_MS - (elapsed_ms % CARET_BLINK_INTERVAL_MS);
        Some(Duration::from_millis(remainder.max(1)))
    }

    pub fn next_wait(&self, now: Instant) -> Duration {
        if self.paused {
            self.remaining_wait
        } else {
            self.next_step_at.saturating_duration_since(now)
        }
    }

    pub fn tick(&mut self, buffer: &mut EditorBuffer, now: Instant) -> TypingTickOutcome {
        if buffer.revision() != self.expected_revision {
            return TypingTickOutcome::CancelledByUserEdit;
        }
        if self.paused {
            return TypingTickOutcome::Paused;
        }
        if self.steps.is_empty() {
            return TypingTickOutcome::Completed(self.meta.clone());
        }
        if now < self.next_step_at {
            return TypingTickOutcome::Idle {
                next_wait: self.next_step_at.saturating_duration_since(now),
            };
        }

        if buffer.cursor_char() != self.expected_cursor_char || buffer.selection_range().is_some() {
            let delay_ms = self.step_cursor_recovery(buffer);
            let next_wait = Duration::from_millis(delay_ms);
            self.last_step_at = now;
            self.current_wait_duration = next_wait;
            self.next_step_at = now + next_wait;
            return TypingTickOutcome::CursorRecovered { next_wait };
        }

        if self.recovery.active {
            self.recovery = CursorRecoveryState::default();
            let settle_ms = self.cadence.arrow_settle_delay_ms(&mut self.rng);
            let next_wait = Duration::from_millis(settle_ms);
            self.last_step_at = now;
            self.current_wait_duration = next_wait;
            self.next_step_at = now + next_wait;
            return TypingTickOutcome::CursorRecovered { next_wait };
        }

        let mut progressed = false;
        let mut applied = 0usize;
        while applied < 4 && now >= self.next_step_at {
            let Some(step) = self.steps.pop_front() else {
                return TypingTickOutcome::Completed(self.meta.clone());
            };
            apply_op(buffer, &step.op);
            self.expected_revision = buffer.revision();
            self.expected_cursor_char = buffer.cursor_char();
            progressed = true;
            applied += 1;
            let wait_ms = self.cadence.scale_pause_ms(step.delay_ms);
            let wait = Duration::from_millis(wait_ms);
            self.last_step_at = now;
            self.current_wait_duration = wait;
            self.next_step_at = now + wait;
            if wait_ms >= 32 {
                break;
            }
        }

        if self.steps.is_empty() {
            return TypingTickOutcome::Completed(self.meta.clone());
        }
        let next_wait = self.next_step_at.saturating_duration_since(now);
        if progressed {
            TypingTickOutcome::Progressed { next_wait }
        } else {
            TypingTickOutcome::Idle { next_wait }
        }
    }

    fn step_cursor_recovery(&mut self, buffer: &mut EditorBuffer) -> u64 {
        if !self.recovery.active {
            self.recovery = CursorRecoveryState {
                active: true,
                ..CursorRecoveryState::default()
            };
        }

        if buffer.selection_range().is_some() {
            self.recovery.overshoot_target_char = None;
            self.recovery.holding = false;
            self.recovery.run_len = 0;
            let movement = next_recovery_arrow(buffer, self.expected_cursor_char);
            self.recovery.last_dir = movement;
            match movement {
                Some(mv) => buffer.move_cursor(mv, false),
                None => buffer.set_cursor(self.expected_cursor_char, false),
            }
            return self.cadence.arrow_tap_delay_ms(&mut self.rng);
        }

        let clamped_target = self.expected_cursor_char.min(buffer.len_chars());
        let (actual_line, actual_col) = buffer.cursor_line_col();
        let (target_line, target_col) = buffer.char_to_line_col(clamped_target);

        if let Some(overshoot_char) = self.recovery.overshoot_target_char {
            if actual_line == target_line && buffer.cursor_char() != overshoot_char {
                let (_, overshoot_col) = buffer.char_to_line_col(overshoot_char);
                let movement = if actual_col < overshoot_col {
                    CursorMove::Right
                } else {
                    CursorMove::Left
                };
                let dist = actual_col.abs_diff(overshoot_col);
                let delay_ms = self.apply_recovery_move(buffer, movement, dist);
                if buffer.cursor_char() == overshoot_char {
                    self.recovery.overshoot_target_char = None;
                    self.recovery.holding = false;
                    self.recovery.run_len = 0;
                    self.recovery.last_dir = None;
                    return self.cadence.arrow_overshoot_pause_ms(&mut self.rng);
                }
                return delay_ms;
            }
            self.recovery.overshoot_target_char = None;
            self.recovery.holding = false;
            self.recovery.run_len = 0;
            self.recovery.last_dir = None;
        }

        if actual_line == target_line
            && !self.recovery.overshoot_decided
            && actual_col.abs_diff(target_col) >= 2
        {
            self.recovery.overshoot_decided = true;
            if self.rng.chance(TYPING_PROB_ARROW_OVERSHOOT) {
                let moving_left = actual_col > target_col;
                let line_len = buffer.line_visible_len(target_line);
                let room = if moving_left {
                    target_col
                } else {
                    line_len.saturating_sub(target_col)
                };
                if room >= 1 {
                    let extra = self
                        .rng
                        .range_usize(1, room.min(TYPING_ARROW_OVERSHOOT_MAX_STEPS));
                    let overshoot_col = if moving_left {
                        target_col - extra
                    } else {
                        target_col + extra
                    };
                    self.recovery.overshoot_target_char =
                        Some(buffer.line_col_to_char(target_line, overshoot_col));
                }
            }
        }

        let movement = next_recovery_arrow(buffer, clamped_target);
        match movement {
            Some(mv) => {
                let dist = match mv {
                    CursorMove::Up | CursorMove::Down => actual_line.abs_diff(target_line),
                    _ => actual_col.abs_diff(target_col),
                };
                self.apply_recovery_move(buffer, mv, dist)
            }
            None => {
                buffer.set_cursor(clamped_target, false);
                self.cadence.arrow_tap_delay_ms(&mut self.rng)
            }
        }
    }

    fn apply_recovery_move(
        &mut self,
        buffer: &mut EditorBuffer,
        movement: CursorMove,
        remaining_dist: usize,
    ) -> u64 {
        if self.recovery.last_dir != Some(movement) {
            self.recovery.last_dir = Some(movement);
            self.recovery.run_len = 0;
            self.recovery.holding = remaining_dist >= TYPING_ARROW_HOLD_MIN_STEPS;
        }
        let step_idx = self.recovery.run_len;
        self.recovery.run_len += 1;
        buffer.move_cursor(movement, false);
        self.cadence
            .arrow_step_delay_ms(self.recovery.holding, step_idx, &mut self.rng)
    }
}

fn next_recovery_arrow(buffer: &EditorBuffer, target_char: usize) -> Option<CursorMove> {
    if let Some(range) = buffer.selection_range() {
        if range.start_char > target_char {
            return Some(CursorMove::Left);
        }
        if range.end_char < target_char {
            return Some(CursorMove::Right);
        }
        let cursor = buffer.cursor_char();
        if cursor > target_char {
            return Some(CursorMove::Left);
        }
        if cursor < target_char {
            return Some(CursorMove::Right);
        }
        return None;
    }

    let clamped_target = target_char.min(buffer.len_chars());
    let (actual_line, actual_col) = buffer.cursor_line_col();
    let (target_line, target_col) = buffer.char_to_line_col(clamped_target);
    if actual_line < target_line {
        Some(CursorMove::Down)
    } else if actual_line > target_line {
        Some(CursorMove::Up)
    } else if actual_col < target_col {
        Some(CursorMove::Right)
    } else if actual_col > target_col {
        Some(CursorMove::Left)
    } else {
        None
    }
}

fn apply_op(buffer: &mut EditorBuffer, op: &TypingOp) {
    match op {
        TypingOp::InsertChar(ch) => {
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            buffer.insert_text(s);
        }
        TypingOp::InsertPair { open, close } => {
            buffer.insert_pair(*open, *close);
        }
        TypingOp::SkipClosing(ch) => {
            if !buffer.skip_closing_char(*ch) {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                buffer.insert_text(s);
            }
        }
        TypingOp::SplitPair => {
            buffer.insert_newline_split_pair();
        }
        TypingOp::EnterWithIndent => {
            buffer.insert_newline_with_indent();
        }
        TypingOp::Backspace { word } => {
            buffer.backspace_with_tab_stops(*word);
        }
        TypingOp::MoveCursor(movement) => {
            buffer.move_cursor(*movement, false);
        }
        TypingOp::InsertTagClose(close_tag) => {
            let pos = buffer.cursor_char();
            buffer.insert_text(close_tag);
            buffer.set_cursor(pos, false);
        }
    }
}

pub fn build_typing_plan(
    line_prefix: &str,
    line_suffix: &str,
    target: &str,
    language: LanguageId,
    config: &AgentTypingConfig,
    auto_close_pairs: bool,
    seed: u64,
) -> Vec<TypingStep> {
    build_typing_plan_with_rng(
        TypingPlanContext {
            line_prefix,
            line_suffix,
            tab_size: TAB_SIZE,
            auto_close_pairs,
        },
        target,
        language,
        config,
        TypingRng::from_seed(seed),
    )
}

struct PendingBlockClose {
    close_idx: usize,
    close_text: String,
    indent: String,
}

fn scale_duration(duration: Duration, ratio: f64) -> Duration {
    if duration.is_zero() {
        return Duration::ZERO;
    }
    duration
        .mul_f64(ratio)
        .min(Duration::from_millis(TYPING_STEP_DELAY_MAX_MS))
}

struct PlannerState<'a> {
    editor: VirtualEditor,
    steps: Vec<TypingStep>,
    cadence: CadenceModel,
    rng: TypingRng,
    pending_fixes: Vec<DelayedFix>,
    pending_close_tags: Vec<String>,
    pending_blocks: Vec<PendingBlockClose>,
    config: &'a AgentTypingConfig,
    auto_close_pairs: bool,
    prev_word: String,
}

struct TypingPlanContext<'a> {
    line_prefix: &'a str,
    line_suffix: &'a str,
    tab_size: usize,
    auto_close_pairs: bool,
}

fn build_typing_plan_with_rng(
    context: TypingPlanContext<'_>,
    target: &str,
    language: LanguageId,
    config: &AgentTypingConfig,
    mut rng: TypingRng,
) -> Vec<TypingStep> {
    let chars: Vec<char> = target.chars().collect();
    let zones = classify_zones(target, language);
    let cadence = CadenceModel::new(config.speed_cpm, &mut rng);
    let mut state = PlannerState {
        editor: VirtualEditor::from_line_context_with_tab_size(
            context.line_prefix,
            context.line_suffix,
            context.tab_size,
        ),
        steps: Vec::with_capacity(chars.len() + 16),
        cadence,
        rng,
        pending_fixes: Vec::new(),
        pending_close_tags: Vec::new(),
        pending_blocks: Vec::new(),
        config,
        auto_close_pairs: context.auto_close_pairs,
        prev_word: String::new(),
    };
    let mut current_word = String::new();
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        let zone = zones.get(i).copied().unwrap_or(TextZone::Code);
        let next_char = chars.get(i + 1).copied();

        if is_word_char(ch) {
            if current_word.is_empty() {
                let word_end = chars[i..]
                    .iter()
                    .take_while(|c| is_word_char(**c))
                    .count();
                let word: String = chars[i..i + word_end].iter().collect();
                state.cadence.enter_word(&word, zone, &mut state.rng);
                if state.config.allow_typos
                    && let Some(ErrorPlan::VarHesitation {
                        stub,
                        pause_ms,
                        word_delete,
                    }) = maybe_plan_var_hesitation(&word, zone, &state.prev_word, &mut state.rng)
                {
                    emit_var_hesitation(
                        &mut state.editor,
                        &mut state.steps,
                        &mut state.cadence,
                        &mut state.rng,
                        &stub,
                        pause_ms,
                        word_delete,
                    );
                }
            }
            current_word.push(ch);
        } else if !current_word.is_empty() {
            state.cadence.leave_word();
            state.prev_word.clone_from(&current_word);
            current_word.clear();
            if state.config.arrow_corrections && !state.pending_fixes.is_empty() {
                emit_delayed_fixes(
                    &mut state.pending_fixes,
                    &mut state.editor,
                    &mut state.steps,
                    &state.cadence,
                    &mut state.rng,
                    false,
                );
            }
        }

        if ch == '\n' {
            if state.config.arrow_corrections && !state.pending_fixes.is_empty() {
                emit_delayed_fixes(
                    &mut state.pending_fixes,
                    &mut state.editor,
                    &mut state.steps,
                    &state.cadence,
                    &mut state.rng,
                    false,
                );
            }
            i += emit_newline(&mut state, &chars, i, language);
            continue;
        }

        if ch == '<' && !state.pending_close_tags.is_empty() {
            let suffix = state.editor.current_line_suffix();
            let rest: String = chars[i..].iter().collect();
            if let Some(pos) = state
                .pending_close_tags
                .iter()
                .rposition(|tag| rest.starts_with(tag) && suffix.starts_with(tag))
            {
                let tag = state.pending_close_tags.remove(pos);
                let tag_len = tag.chars().count();
                for _ in 0..tag_len {
                    state.editor.move_cursor(CursorMove::Right);
                    state.steps.push(TypingStep {
                        op: TypingOp::MoveCursor(CursorMove::Right),
                        delay_ms: state.cadence.arrow_hold_delay_ms(&mut state.rng),
                    });
                }
                i += tag_len;
                continue;
            }
        }

        if state.auto_close_pairs && can_skip_closing_at(&state.editor, ch, language) {
            let use_right = state.rng.chance(TYPING_PROB_SKIP_PAIR_WITH_RIGHT_ARROW);
            let op = if use_right {
                TypingOp::MoveCursor(CursorMove::Right)
            } else {
                TypingOp::SkipClosing(ch)
            };
            state.editor.skip_closing(ch);
            let delay_ms = if use_right {
                state.cadence.arrow_hold_delay_ms(&mut state.rng)
            } else {
                state.cadence.next_char_delay_ms(
                    ch,
                    zone,
                    next_char,
                    &state.prev_word,
                    &mut state.rng,
                )
            };
            state.steps.push(TypingStep { op, delay_ms });
            i += 1;
            continue;
        }

        if state.auto_close_pairs
            && let Some(close) = closing_pair_for(ch, language)
            && can_auto_close_at(&state.editor, ch, language)
        {
            let same_line = remaining_has_matching_closer_on_same_line(&chars, i, ch, close);
            let leading = if same_line {
                String::new()
            } else {
                state.editor.leading_whitespace(state.editor.line)
            };
            let multiline_close_idx = if same_line {
                None
            } else {
                find_matching_multiline_closer(&chars, &zones, i, ch, close, &leading)
            };
            let wrapping_opener = !same_line
                && multiline_close_idx.is_none()
                && should_auto_pair_wrapping_opener(&chars, &zones, i, ch, close);
            if same_line || multiline_close_idx.is_some() || wrapping_opener {
                state.editor.insert_pair(ch, close);
                if let Some(close_idx) = multiline_close_idx {
                    state.pending_blocks.push(PendingBlockClose {
                        close_idx,
                        close_text: close.to_string(),
                        indent: leading,
                    });
                }
                let delay_ms = state.cadence.next_char_delay_ms(
                    ch,
                    zone,
                    next_char,
                    &state.prev_word,
                    &mut state.rng,
                );
                state.steps.push(TypingStep {
                    op: TypingOp::InsertPair { open: ch, close },
                    delay_ms,
                });
                i += 1;
                continue;
            }
        }

        if state.config.allow_typos
            && let Some(plan) = maybe_plan_char_error(&chars, i, zone, &mut state.rng)
        {
            let consumed = emit_error_plan(&mut state, plan, ch, zone, next_char);
            if consumed > 0 {
                i += consumed;
                continue;
            }
        }

        state.editor.insert_char(ch);
        let delay_ms = state.cadence.next_char_delay_ms(
            ch,
            zone,
            next_char,
            &state.prev_word,
            &mut state.rng,
        );
        state.steps.push(TypingStep {
            op: TypingOp::InsertChar(ch),
            delay_ms,
        });

        if state.auto_close_pairs
            && ch == '>'
            && let Some(close_tag) = auto_tag_after_gt(&state.editor, language)
        {
            let same_line = remaining_has_tag_close(&chars, i + 1, &close_tag);
            let leading = if same_line {
                String::new()
            } else {
                state.editor.leading_whitespace(state.editor.line)
            };
            let multiline_close_idx = if same_line {
                None
            } else {
                find_matching_multiline_tag_close(&chars, &zones, i + 1, &close_tag, &leading)
            };
            if same_line || multiline_close_idx.is_some() {
                let line = state.editor.line;
                let col = state.editor.col;
                state.editor.insert_str(&close_tag);
                state.editor.line = line;
                state.editor.col = col;
                if let Some(close_idx) = multiline_close_idx {
                    state.pending_blocks.push(PendingBlockClose {
                        close_idx,
                        close_text: close_tag.clone(),
                        indent: leading,
                    });
                } else {
                    state.pending_close_tags.push(close_tag.clone());
                }
                state.steps.push(TypingStep {
                    op: TypingOp::InsertTagClose(close_tag),
                    delay_ms: 8,
                });
            }
        }

        i += 1;
    }

    if !state.pending_fixes.is_empty() {
        emit_delayed_fixes(
            &mut state.pending_fixes,
            &mut state.editor,
            &mut state.steps,
            &state.cadence,
            &mut state.rng,
            true,
        );
    }

    state.steps
}

fn emit_var_hesitation(
    editor: &mut VirtualEditor,
    steps: &mut Vec<TypingStep>,
    cadence: &mut CadenceModel,
    rng: &mut TypingRng,
    stub: &str,
    pause_ms: u64,
    word_delete: bool,
) {
    let stub_chars: Vec<char> = stub.chars().collect();
    for (idx, sc) in stub_chars.iter().copied().enumerate() {
        editor.insert_char(sc);
        let char_delay = cadence.next_char_delay_ms(sc, TextZone::Code, None, "", rng);
        let scaled_pause = cadence.scale_pause_ms(pause_ms);
        let delay_ms = if idx + 1 == stub_chars.len() {
            char_delay.max(scaled_pause)
        } else {
            char_delay
        };
        steps.push(TypingStep {
            op: TypingOp::InsertChar(sc),
            delay_ms,
        });
    }
    let retype_delay = cadence.retype_delay_ms(rng);
    if word_delete {
        editor.backspace(true);
        steps.push(TypingStep {
            op: TypingOp::Backspace { word: true },
            delay_ms: retype_delay,
        });
    } else {
        let burst = rng.chance(TYPING_PROB_BURST_BACKSPACE);
        for idx in 0..stub_chars.len() {
            editor.backspace(false);
            let delay_ms = if idx + 1 == stub_chars.len() {
                retype_delay
            } else {
                cadence.backspace_delay_ms(rng, burst)
            };
            steps.push(TypingStep {
                op: TypingOp::Backspace { word: false },
                delay_ms,
            });
        }
    }
}

fn emit_error_plan(
    state: &mut PlannerState<'_>,
    plan: ErrorPlan,
    expected: char,
    zone: TextZone,
    next_char: Option<char>,
) -> usize {
    match plan {
        ErrorPlan::AdjacentKept { wrong } => {
            state.editor.insert_char(wrong);
            let delay_ms = state.cadence.next_char_delay_ms(
                wrong,
                zone,
                next_char,
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(wrong),
                delay_ms,
            });
            1
        }
        ErrorPlan::AdjacentFixed { wrong, pause_ms } => {
            let err_line = state.editor.line;
            let err_col = state.editor.col;
            state.editor.insert_char(wrong);
            let delay_ms = state.cadence.next_char_delay_ms(
                wrong,
                zone,
                next_char,
                &state.prev_word,
                &mut state.rng,
            );
            let is_delayed = can_queue_delayed_fix(
                &state.pending_fixes,
                state.config.arrow_corrections,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(wrong),
                delay_ms: if is_delayed {
                    delay_ms
                } else {
                    delay_ms.max(state.cadence.scale_pause_ms(pause_ms))
                },
            });
            if is_delayed {
                state.pending_fixes.push(DelayedFix {
                    line: err_line,
                    col: err_col,
                    expected,
                    wrong,
                });
                return 1;
            }
            let retype_delay = state.cadence.retype_delay_ms(&mut state.rng);
            state.editor.backspace(false);
            state.steps.push(TypingStep {
                op: TypingOp::Backspace { word: false },
                delay_ms: retype_delay,
            });
            state.editor.insert_char(expected);
            let fix_delay = state.cadence.next_char_delay_ms(
                expected,
                zone,
                next_char,
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(expected),
                delay_ms: fix_delay,
            });
            1
        }
        ErrorPlan::Transposition {
            first,
            second,
            pause_ms,
        } => {
            let burst = state.rng.chance(TYPING_PROB_BURST_BACKSPACE);
            state.editor.insert_char(first);
            let d1 = state.cadence.next_char_delay_ms(
                first,
                zone,
                Some(second),
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(first),
                delay_ms: d1,
            });
            state.editor.insert_char(second);
            let d2 = state.cadence.next_char_delay_ms(
                second,
                zone,
                next_char,
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(second),
                delay_ms: d2.max(state.cadence.scale_pause_ms(pause_ms)),
            });
            state.editor.backspace(false);
            let bs_delay = state.cadence.backspace_delay_ms(&mut state.rng, burst);
            state.steps.push(TypingStep {
                op: TypingOp::Backspace { word: false },
                delay_ms: bs_delay,
            });
            state.editor.backspace(false);
            let retype_delay = state.cadence.retype_delay_ms(&mut state.rng);
            state.steps.push(TypingStep {
                op: TypingOp::Backspace { word: false },
                delay_ms: retype_delay,
            });
            state.editor.insert_char(expected);
            let d3 = state.cadence.next_char_delay_ms(
                expected,
                zone,
                Some(first),
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(expected),
                delay_ms: d3,
            });
            state.editor.insert_char(first);
            let d4 = state.cadence.next_char_delay_ms(
                first,
                zone,
                next_char,
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(first),
                delay_ms: d4,
            });
            2
        }
        ErrorPlan::DoubleChar { ch, pause_ms } => {
            state.editor.insert_char(ch);
            let d1 = state.cadence.next_char_delay_ms(
                ch,
                zone,
                Some(ch),
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(ch),
                delay_ms: d1,
            });
            state.editor.insert_char(ch);
            let d2 = state.cadence.next_char_delay_ms(
                ch,
                zone,
                next_char,
                &state.prev_word,
                &mut state.rng,
            );
            state.steps.push(TypingStep {
                op: TypingOp::InsertChar(ch),
                delay_ms: d2.max(state.cadence.scale_pause_ms(pause_ms)),
            });
            state.editor.backspace(false);
            let retype_delay = state.cadence.retype_delay_ms(&mut state.rng);
            state.steps.push(TypingStep {
                op: TypingOp::Backspace { word: false },
                delay_ms: retype_delay,
            });
            1
        }
        ErrorPlan::VarHesitation { .. } => 0,
    }
}

fn emit_newline(
    state: &mut PlannerState<'_>,
    chars: &[char],
    newline_idx: usize,
    language: LanguageId,
) -> usize {
    if let Some(consumed) = try_step_past_pending_block(state, chars, newline_idx) {
        return consumed;
    }

    let delay_ms = state.cadence.newline_delay_ms(&mut state.rng);
    let next_indent_chars: Vec<char> = chars[newline_idx + 1..]
        .iter()
        .copied()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let next_indent: String = next_indent_chars.iter().collect();

    let think_pause_ms =
        newline_think_pause_ms(&state.cadence, &mut state.rng, chars, newline_idx);

    if state.auto_close_pairs && can_split_pair_at(&state.editor, language) {
        let (middle_indent, _) = state.editor.insert_newline_split_pair();
        state.steps.push(TypingStep {
            op: TypingOp::SplitPair,
            delay_ms,
        });
        return trim_auto_indent_to_match(state, &middle_indent, &next_indent, think_pause_ms);
    }

    let auto_indent = predicted_auto_indent(&state.editor);
    state.editor.insert_newline_with_indent();
    state.steps.push(TypingStep {
        op: TypingOp::EnterWithIndent,
        delay_ms,
    });
    trim_auto_indent_to_match(state, &auto_indent, &next_indent, think_pause_ms)
}

fn trim_auto_indent_to_match(
    state: &mut PlannerState<'_>,
    auto_indent: &str,
    next_indent: &str,
    think_pause_ms: Option<u64>,
) -> usize {
    if next_indent.starts_with(auto_indent) {
        apply_newline_think_pause(&mut state.steps, think_pause_ms);
        return 1 + auto_indent.chars().count();
    }
    let common = common_prefix_chars(auto_indent, next_indent);
    while state.editor.col > common {
        let prev = state.editor.col;
        state.editor.backspace(false);
        if state.editor.col == prev {
            break;
        }
        state.steps.push(TypingStep {
            op: TypingOp::Backspace { word: false },
            delay_ms: state.cadence.backspace_delay_ms(&mut state.rng, true),
        });
    }
    apply_newline_think_pause(&mut state.steps, think_pause_ms);
    1 + state.editor.col.min(common)
}

fn try_step_past_pending_block(
    state: &mut PlannerState<'_>,
    chars: &[char],
    newline_idx: usize,
) -> Option<usize> {
    let close_idx = next_non_ws_idx_on_line(chars, newline_idx + 1)?;
    let pending = state.pending_blocks.last()?;
    if pending.close_idx != close_idx {
        return None;
    }
    if state.editor.line + 1 >= state.editor.line_count() {
        return None;
    }
    let next_line = state.editor.line_text(state.editor.line + 1);
    let expected_prefix = format!("{}{}", pending.indent, pending.close_text);
    if !next_line.starts_with(&expected_prefix) {
        return None;
    }

    let pending = state.pending_blocks.pop()?;
    let target_col = expected_prefix.chars().count();
    let down_delay = state.cadence.newline_delay_ms(&mut state.rng);
    state.editor.move_cursor(CursorMove::Down);
    state.steps.push(TypingStep {
        op: TypingOp::MoveCursor(CursorMove::Down),
        delay_ms: down_delay,
    });

    while state.editor.col < target_col {
        let prev = state.editor.col;
        state.editor.move_cursor(CursorMove::Right);
        if state.editor.col == prev {
            break;
        }
        state.steps.push(TypingStep {
            op: TypingOp::MoveCursor(CursorMove::Right),
            delay_ms: state.cadence.arrow_hold_delay_ms(&mut state.rng),
        });
    }
    while state.editor.col > target_col {
        let prev = state.editor.col;
        state.editor.move_cursor(CursorMove::Left);
        if state.editor.col == prev {
            break;
        }
        state.steps.push(TypingStep {
            op: TypingOp::MoveCursor(CursorMove::Left),
            delay_ms: state.cadence.arrow_hold_delay_ms(&mut state.rng),
        });
    }

    let close_len = pending.close_text.chars().count();
    Some((close_idx - newline_idx) + close_len)
}

fn apply_newline_think_pause(steps: &mut [TypingStep], think_pause_ms: Option<u64>) {
    if let (Some(pause_ms), Some(last)) = (think_pause_ms, steps.last_mut()) {
        last.delay_ms = last.delay_ms.max(pause_ms);
    }
}

fn newline_think_pause_ms(
    cadence: &CadenceModel,
    rng: &mut TypingRng,
    chars: &[char],
    newline_idx: usize,
) -> Option<u64> {
    let next_non_ws = chars[newline_idx + 1..]
        .iter()
        .copied()
        .find(|ch| *ch != ' ' && *ch != '\t')?;
    if next_non_ws == '\n' || matches!(next_non_ws, '}' | ')' | ']' | ';') {
        return None;
    }

    let mut back = newline_idx;
    while back > 0 && matches!(chars[back - 1], ' ' | '\t') {
        back -= 1;
    }
    let prev_line_blank = back == 0 || chars[back - 1] == '\n';
    let after_open_brace = back > 0 && chars[back - 1] == '{';
    let is_block_boundary = prev_line_blank || after_open_brace;
    let chance = if is_block_boundary {
        TYPING_PROB_BLOCK_THINK
    } else {
        TYPING_PROB_NEWLINE_THINK
    };
    if rng.chance(chance) {
        Some(cadence.line_think_pause_ms(is_block_boundary, rng))
    } else {
        None
    }
}

fn common_prefix_chars(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(ca, cb)| ca == cb)
        .count()
}

fn remaining_has_tag_close(chars: &[char], from_idx: usize, close_tag: &str) -> bool {
    let rest: String = chars[from_idx..].iter().collect();
    if let Some(newline) = rest.find('\n') {
        rest[..newline].contains(close_tag)
    } else {
        rest.contains(close_tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replay_steps(initial: &str, insert_at: usize, steps: &[TypingStep]) -> EditorBuffer {
        let mut buf = EditorBuffer::from_raw_text(initial);
        buf.set_cursor(insert_at, false);
        for step in steps {
            apply_op(&mut buf, &step.op);
        }
        buf
    }

    #[test]
    fn code_typing_with_typos_and_arrows_matches_exact_target() {
        let target = "let temperatura = -5;\nif (temperatura <= 0) {\n    console.log(\"Mroz\");\n} else {\n    console.log(\"Cieplo\");\n}";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: true,
            arrow_corrections: true,
        };
        let mut saw_backspace = false;
        for seed in 1..=16 {
            let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, seed);
            saw_backspace |= steps
                .iter()
                .any(|s| matches!(s.op, TypingOp::Backspace { .. }));
            let buf = replay_steps("", 0, &steps);
            let target_no_string_check = buf.text_string();
            assert_eq!(
                target_no_string_check.lines().count(),
                target.lines().count(),
                "seed={seed} line count mismatch:\n{target_no_string_check}"
            );
            let cfg_exact = AgentTypingConfig {
                enabled: true,
                speed_cpm: 512,
                allow_typos: false,
                arrow_corrections: false,
            };
            let exact_steps =
                build_typing_plan("", "", target, LanguageId::Javascript, &cfg_exact, true, seed);
            let exact_buf = replay_steps("", 0, &exact_steps);
            assert_eq!(exact_buf.text_string(), target);
        }
        assert!(saw_backspace);
    }

    #[test]
    fn code_only_snippet_never_keeps_typos() {
        let target = "function sumValues(firstValue, secondValue) {\n    return firstValue + secondValue;\n}";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: true,
            arrow_corrections: true,
        };
        for seed in 1..=32 {
            let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, seed);
            let buf = replay_steps("", 0, &steps);
            assert_eq!(
                buf.text_string(),
                target,
                "seed={seed} produced typo in code:\n{}",
                buf.text_string()
            );
        }
    }

    #[test]
    fn auto_pairs_never_double_closing_brackets() {
        let target = "console.log(\"ok\");\nconst arr = [1, 2, 3];";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: true,
        };
        let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, 5);
        assert!(
            steps
                .iter()
                .any(|s| matches!(s.op, TypingOp::InsertPair { open: '(', close: ')' }))
        );
        let buf = replay_steps("", 0, &steps);
        assert_eq!(buf.text_string(), target);
    }

    #[test]
    fn disabled_auto_close_pairs_emits_only_literal_inserts() {
        let target = "console.log(\"ok\");\n<div>hi</div>";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let steps = build_typing_plan("", "", target, LanguageId::Html, &cfg, false, 5);
        assert!(steps.iter().all(|s| !matches!(
            s.op,
            TypingOp::InsertPair { .. }
                | TypingOp::SkipClosing(_)
                | TypingOp::SplitPair
                | TypingOp::InsertTagClose(_)
        )));
        let buf = replay_steps("", 0, &steps);
        assert_eq!(buf.text_string(), target);

        let split_steps = build_typing_plan("{", "}", "\nx", LanguageId::Javascript, &cfg, false, 1);
        assert!(split_steps.iter().all(|s| !matches!(s.op, TypingOp::SplitPair)));
    }

    #[test]
    fn html_inline_tag_auto_closes_without_doubling() {
        let target = "<div class=\"box\">hello</div>";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let steps = build_typing_plan("", "", target, LanguageId::Html, &cfg, true, 1);
        let buf = replay_steps("", 0, &steps);
        assert_eq!(buf.text_string(), target);
    }

    #[test]
    fn session_cancels_when_user_edits_buffer() {
        let mut buf = EditorBuffer::from_raw_text("");
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 256,
            allow_typos: false,
            arrow_corrections: false,
        };
        let meta = TypingPlanMeta {
            tab_id: "tab-1".to_owned(),
            model_used: "test".to_owned(),
            fallback_from: None,
            difficulty: TaskDifficulty::Simple,
        };
        let mut session = TypingSession::start(
            &mut buf,
            0,
            "let a = 1;",
            LanguageId::Javascript,
            &cfg,
            true,
            meta,
        );
        let now = Instant::now();
        let first = session.tick(&mut buf, now);
        assert!(matches!(first, TypingTickOutcome::Progressed { .. }));
        buf.insert_text("x");
        let after_edit = session.tick(&mut buf, now + Duration::from_secs(2));
        assert_eq!(after_edit, TypingTickOutcome::CancelledByUserEdit);
    }

    #[test]
    fn toggle_pause_preserves_remaining_steps_and_resumes() {
        let target = "let a = 1;";
        let mut buf = EditorBuffer::from_raw_text("");
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 256,
            allow_typos: false,
            arrow_corrections: false,
        };
        let meta = TypingPlanMeta {
            tab_id: "tab-pause".to_owned(),
            model_used: "test".to_owned(),
            fallback_from: None,
            difficulty: TaskDifficulty::Simple,
        };
        let mut session = TypingSession::start(
            &mut buf,
            0,
            target,
            LanguageId::Javascript,
            &cfg,
            true,
            meta,
        );
        let mut now = Instant::now();
        let first = session.tick(&mut buf, now);
        assert!(matches!(first, TypingTickOutcome::Progressed { .. }));
        let snapshot_before_pause = buf.text_string();
        assert!(!snapshot_before_pause.is_empty());

        assert!(session.toggle_pause(now));
        assert!(session.is_paused());
        assert_eq!(
            session.tick(&mut buf, now + Duration::from_secs(10)),
            TypingTickOutcome::Paused
        );
        assert_eq!(buf.text_string(), snapshot_before_pause);

        now += Duration::from_secs(10);
        assert!(!session.toggle_pause(now));
        assert!(!session.is_paused());

        let mut completed = false;
        for _ in 0..128 {
            match session.tick(&mut buf, now) {
                TypingTickOutcome::Completed(_) => {
                    completed = true;
                    break;
                }
                TypingTickOutcome::Idle { next_wait }
                | TypingTickOutcome::Progressed { next_wait }
                | TypingTickOutcome::CursorRecovered { next_wait } => {
                    now += next_wait;
                }
                TypingTickOutcome::Paused | TypingTickOutcome::CancelledByUserEdit => {
                    panic!("unexpected typing outcome while resuming");
                }
            }
        }
        assert!(completed);
        assert_eq!(buf.text_string(), target);
    }

    #[test]
    fn cursor_moved_away_recovers_via_arrow_keys_before_typing() {
        use crate::constants::agent::TYPING_ARROW_SETTLE_MIN_MS;

        let target = "const wyniki = [12, 0, 25];";
        let mut buf = EditorBuffer::from_raw_text("");
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let meta = TypingPlanMeta {
            tab_id: "tab-cursor".to_owned(),
            model_used: "test".to_owned(),
            fallback_from: None,
            difficulty: TaskDifficulty::Simple,
        };
        let mut session = TypingSession::start(
            &mut buf,
            0,
            target,
            LanguageId::Javascript,
            &cfg,
            true,
            meta,
        );
        let mut now = Instant::now();
        for _ in 0..8 {
            match session.tick(&mut buf, now) {
                TypingTickOutcome::Progressed { next_wait }
                | TypingTickOutcome::Idle { next_wait } => {
                    now += next_wait;
                }
                other => panic!("unexpected outcome before cursor move: {other:?}"),
            }
        }
        let expected_cursor = session.expected_cursor_char();
        assert!(expected_cursor > 2);

        buf.set_cursor(0, false);
        let mut recovery_steps = 0usize;
        let mut prev_cursor = 0usize;
        while buf.cursor_char() != expected_cursor || session.recovery.active {
            match session.tick(&mut buf, now) {
                TypingTickOutcome::CursorRecovered { next_wait } => {
                    recovery_steps += 1;
                    let current = buf.cursor_char();
                    if current == prev_cursor {
                        assert_eq!(current, expected_cursor);
                        assert!(next_wait >= Duration::from_millis(TYPING_ARROW_SETTLE_MIN_MS / 2));
                        now += next_wait;
                        break;
                    }
                    assert_eq!(current.abs_diff(prev_cursor), 1);
                    prev_cursor = current;
                    now += next_wait;
                }
                other => panic!("expected cursor recovery, got {other:?}"),
            }
        }
        assert!(recovery_steps > expected_cursor);
        assert_eq!(buf.cursor_char(), expected_cursor);

        let mut completed = false;
        for _ in 0..256 {
            match session.tick(&mut buf, now) {
                TypingTickOutcome::Completed(_) => {
                    completed = true;
                    break;
                }
                TypingTickOutcome::Idle { next_wait }
                | TypingTickOutcome::Progressed { next_wait }
                | TypingTickOutcome::CursorRecovered { next_wait } => {
                    now += next_wait;
                }
                TypingTickOutcome::Paused | TypingTickOutcome::CancelledByUserEdit => {
                    panic!("unexpected typing outcome after recovery");
                }
            }
        }
        assert!(completed);
        assert_eq!(buf.text_string(), target);
    }

    #[test]
    fn delayed_arrow_fix_uses_settle_pause_and_supports_overshoot() {
        use crate::constants::agent::TYPING_ARROW_SETTLE_MIN_MS;

        let target = "const wyniki = [12, 0, 25, 8, 30];\nfunction suma(wartosc) { return wartosc; }";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: true,
            arrow_corrections: true,
        };
        let mut saw_settle_after_arrow = false;
        let mut saw_direction_reversal = false;
        for seed in 1..=128 {
            let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, seed);
            for pair in steps.windows(2) {
                if let (TypingOp::MoveCursor(a), TypingOp::MoveCursor(b)) = (&pair[0].op, &pair[1].op)
                    && matches!(
                        (a, b),
                        (CursorMove::Left, CursorMove::Right)
                            | (CursorMove::Right, CursorMove::Left)
                    )
                {
                    saw_direction_reversal = true;
                }
                if matches!(pair[0].op, TypingOp::MoveCursor(_))
                    && matches!(pair[1].op, TypingOp::InsertChar(_))
                    && pair[0].delay_ms >= TYPING_ARROW_SETTLE_MIN_MS / 2
                {
                    saw_settle_after_arrow = true;
                }
            }
        }
        assert!(saw_settle_after_arrow);
        assert!(saw_direction_reversal);
    }

    #[test]
    fn reaction_pause_precedes_backspace_when_fixing_typo() {
        use crate::constants::agent::{TYPING_REACTION_MIN_MS, TYPING_RETYPE_PAUSE_MIN_MS};

        let target = "const wyniki = [12, 0, 25, 8, 30];\nfunction suma(wartosc) { return wartosc; }";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: true,
            arrow_corrections: false,
        };
        let min_reaction = TYPING_REACTION_MIN_MS / 2;
        let min_retype = TYPING_RETYPE_PAUSE_MIN_MS / 2;
        let mut checked = 0usize;
        for seed in 1..=64 {
            let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, seed);
            for pair in steps.windows(2) {
                if matches!(pair[0].op, TypingOp::InsertChar(_))
                    && matches!(pair[1].op, TypingOp::Backspace { .. })
                {
                    assert!(
                        pair[0].delay_ms >= min_reaction,
                        "seed={seed} expected reaction pause before backspace, got {}ms",
                        pair[0].delay_ms
                    );
                    checked += 1;
                }
                if matches!(pair[0].op, TypingOp::Backspace { .. })
                    && matches!(pair[1].op, TypingOp::InsertChar(_))
                {
                    assert!(
                        pair[0].delay_ms >= min_retype,
                        "seed={seed} expected retype pause after backspace, got {}ms",
                        pair[0].delay_ms
                    );
                }
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn newline_sometimes_adds_longer_thinking_pause_and_blinks_caret() {
        use crate::constants::agent::TYPING_BLINK_PAUSE_THRESHOLD_MS;

        let target = "const a = 1;\nconst b = 2;\n\nfunction suma(x, y) {\n    return x + y;\n}";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let threshold = TYPING_BLINK_PAUSE_THRESHOLD_MS / 2;
        let mut saw_long_pause = false;
        for seed in 1..=32 {
            let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, seed);
            if steps.iter().any(|step| {
                matches!(step.op, TypingOp::EnterWithIndent | TypingOp::SplitPair)
                    && step.delay_ms >= threshold
            }) {
                saw_long_pause = true;
                break;
            }
        }
        assert!(saw_long_pause);

        let mut buffer = EditorBuffer::empty();
        let meta = TypingPlanMeta {
            tab_id: "tab-1".to_owned(),
            model_used: "test".to_owned(),
            fallback_from: None,
            difficulty: TaskDifficulty::Simple,
        };
        let mut session = TypingSession::start(
            &mut buffer,
            0,
            "a\nb",
            LanguageId::Javascript,
            &cfg,
            true,
            meta,
        );
        let base = Instant::now();
        session.last_step_at = base;
        session.current_wait_duration = Duration::from_millis(TYPING_BLINK_PAUSE_THRESHOLD_MS * 2);
        assert!(session.is_thinking_pause());
        assert!(session.caret_blink_on(base));
        assert!(!session.caret_blink_on(base + Duration::from_millis(CARET_BLINK_INTERVAL_MS)));
        assert!(session.caret_blink_on(base + Duration::from_millis(CARET_BLINK_INTERVAL_MS * 2)));
        assert_eq!(
            session.next_caret_blink_wait(base + Duration::from_millis(300)),
            Some(Duration::from_millis(CARET_BLINK_INTERVAL_MS - 300))
        );

        session.current_wait_duration = Duration::from_millis(128);
        assert!(!session.is_thinking_pause());
        assert!(session.caret_blink_on(base + Duration::from_millis(CARET_BLINK_INTERVAL_MS)));
        assert_eq!(session.next_caret_blink_wait(base), None);
    }

    #[test]
    fn typing_delays_have_bursts_and_human_pauses_not_flat_rhythm() {
        use crate::constants::agent::TYPING_BLINK_PAUSE_THRESHOLD_MS;

        let target = "const wyniki = [12, 0, 25, 8, 30];\nfunction suma(wartosc) {\n    console.log(wartosc);\n    return wartosc;\n}";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 256,
            allow_typos: false,
            arrow_corrections: false,
        };
        let steps = build_typing_plan("", "", target, LanguageId::Javascript, &cfg, true, 7);
        let min_delay = steps.iter().map(|s| s.delay_ms).min().unwrap_or(0);
        let max_delay = steps.iter().map(|s| s.delay_ms).max().unwrap_or(0);
        let blink_pauses = steps
            .iter()
            .filter(|s| s.delay_ms >= TYPING_BLINK_PAUSE_THRESHOLD_MS)
            .count();
        assert!(min_delay < 100, "expected fast burst key, got min={min_delay}ms");
        assert!(max_delay >= 1024, "expected real thinking pause, got max={max_delay}ms");
        assert!(blink_pauses >= 2, "expected multiple blinking pauses, got {blink_pauses}");
    }

    #[test]
    fn typing_plan_respects_four_space_tab_size() {
        let target = "fn main() {\n    println!(\"hi\");\n}";
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let steps = build_typing_plan_with_rng(
            TypingPlanContext {
                line_prefix: "",
                line_suffix: "",
                tab_size: 4,
                auto_close_pairs: true,
            },
            target,
            LanguageId::Rust,
            &cfg,
            TypingRng::from_seed(3),
        );
        let mut buf = EditorBuffer::empty();
        buf.set_tab_size(4);
        for step in &steps {
            apply_op(&mut buf, &step.op);
        }
        assert_eq!(buf.text_string(), target);
    }

    fn plan_with_tab_size(
        target: &str,
        language: LanguageId,
        tab_size: usize,
        cfg: &AgentTypingConfig,
        seed: u64,
    ) -> (Vec<TypingStep>, EditorBuffer) {
        let steps = build_typing_plan_with_rng(
            TypingPlanContext {
                line_prefix: "",
                line_suffix: "",
                tab_size,
                auto_close_pairs: true,
            },
            target,
            language,
            cfg,
            TypingRng::from_seed(seed),
        );
        let mut buf = EditorBuffer::empty();
        buf.set_tab_size(tab_size);
        for step in &steps {
            apply_op(&mut buf, &step.op);
        }
        (steps, buf)
    }

    #[test]
    fn csharp_multiline_braces_use_insert_pair_split_and_step_down() {
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: true,
        };
        let target_4 = "class Program\n{\n    static void Main()\n    {\n        Console.WriteLine(\"Hi\");\n    }\n}";
        let (steps_4, buf_4) = plan_with_tab_size(target_4, LanguageId::CSharp, 4, &cfg, 11);
        assert_eq!(buf_4.text_string(), target_4);
        assert!(
            steps_4
                .iter()
                .filter(|s| matches!(s.op, TypingOp::InsertPair { open: '{', close: '}' }))
                .count()
                >= 2
        );
        assert!(
            steps_4
                .iter()
                .filter(|s| matches!(s.op, TypingOp::SplitPair))
                .count()
                >= 2
        );
        assert!(
            steps_4
                .iter()
                .filter(|s| matches!(s.op, TypingOp::MoveCursor(CursorMove::Down)))
                .count()
                >= 2
        );

        let target_2 = "class Program\n{\n  static void Main()\n  {\n    Console.WriteLine(\"Hi\");\n  }\n}";
        let (steps_2, buf_2) = plan_with_tab_size(target_2, LanguageId::CSharp, 2, &cfg, 11);
        assert_eq!(buf_2.text_string(), target_2);
        assert!(
            steps_2
                .iter()
                .filter(|s| matches!(s.op, TypingOp::SplitPair))
                .count()
                >= 2
        );
    }

    #[test]
    fn multiline_blocks_cover_else_object_array_call_and_empty_block() {
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: true,
        };
        let cases = [
            (
                "if (ok) {\n  run();\n} else {\n  stop();\n}",
                LanguageId::Javascript,
                true,
            ),
            (
                "const obj = {\n  a: 1\n};",
                LanguageId::Javascript,
                true,
            ),
            (
                "foo({\n  a: 1\n})",
                LanguageId::Javascript,
                true,
            ),
            (
                "const items = [\n  1,\n  2,\n];",
                LanguageId::Javascript,
                true,
            ),
            (
                "const sum = (\n  1 + 2\n);",
                LanguageId::Javascript,
                true,
            ),
            (
                "{\n}",
                LanguageId::Javascript,
                false,
            ),
        ];
        for (idx, (target, language, expect_split)) in cases.iter().enumerate() {
            let (steps, buf) = plan_with_tab_size(target, *language, 2, &cfg, 10 + idx as u64);
            assert_eq!(buf.text_string(), *target, "mismatch for case {idx}:\n{target}");
            let saw_split = steps.iter().any(|s| matches!(s.op, TypingOp::SplitPair));
            let saw_down = steps
                .iter()
                .any(|s| matches!(s.op, TypingOp::MoveCursor(CursorMove::Down)));
            assert_eq!(
                saw_split, *expect_split,
                "unexpected SplitPair={saw_split} for case {idx}:\n{target}"
            );
            assert_eq!(
                saw_down, *expect_split,
                "unexpected MoveCursor(Down)={saw_down} for case {idx}:\n{target}"
            );
        }
    }

    #[test]
    fn multiline_nested_html_tags_auto_close_split_and_step_down() {
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let target = "<div>\n  <div>\n    hi\n  </div>\n</div>";
        let (steps, buf) = plan_with_tab_size(target, LanguageId::Html, 2, &cfg, 7);
        assert_eq!(buf.text_string(), target);
        assert_eq!(
            steps
                .iter()
                .filter(|s| matches!(s.op, TypingOp::InsertTagClose(ref tag) if tag == "</div>"))
                .count(),
            2
        );
        assert_eq!(
            steps
                .iter()
                .filter(|s| matches!(s.op, TypingOp::SplitPair))
                .count(),
            2
        );
        assert_eq!(
            steps
                .iter()
                .filter(|s| matches!(s.op, TypingOp::MoveCursor(CursorMove::Down)))
                .count(),
            2
        );

        let with_void = "<div>\n  <br />\n  <span>ok</span>\n</div>";
        let (void_steps, void_buf) = plan_with_tab_size(with_void, LanguageId::Html, 2, &cfg, 9);
        assert_eq!(void_buf.text_string(), with_void);
        assert!(void_steps.iter().any(|s| matches!(s.op, TypingOp::SplitPair)));
    }

    #[test]
    fn multiline_blocks_with_typos_and_arrows_match_exact_target() {
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: true,
            arrow_corrections: true,
        };
        let target = "class Program\n{\n    static void Main()\n    {\n        var count = 1;\n        var total = count + 2;\n    }\n}";
        for seed in 1..=32 {
            let (steps, buf) = plan_with_tab_size(target, LanguageId::CSharp, 4, &cfg, seed);
            assert_eq!(
                buf.text_string(),
                target,
                "seed={seed} mismatch:\n{}",
                buf.text_string()
            );
            assert!(
                steps.iter().any(|s| matches!(s.op, TypingOp::SplitPair)),
                "seed={seed} missing SplitPair"
            );
        }
    }

    #[test]
    fn wrapping_openers_auto_pair_and_skip_matching_closers() {
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let cases = [
            ("foo({\n  a: 1\n})", 1usize, 1usize),
            ("const f = (x) => ({\n  value: x\n});", 2usize, 1usize),
            ("foo(bar({\n  a: 1\n}))", 2usize, 1usize),
            ("foo({\n  a: 1\n}, [\n  2\n])", 1usize, 1usize),
        ];
        for (idx, (target, min_paren_pairs, min_brace_pairs)) in cases.iter().enumerate() {
            let (steps, buf) = plan_with_tab_size(target, LanguageId::Javascript, 2, &cfg, 20 + idx as u64);
            assert_eq!(buf.text_string(), *target, "mismatch for case {idx}:\n{target}");
            let paren_pairs = steps
                .iter()
                .filter(|s| matches!(s.op, TypingOp::InsertPair { open: '(', close: ')' }))
                .count();
            let brace_pairs = steps
                .iter()
                .filter(|s| matches!(s.op, TypingOp::InsertPair { open: '{', close: '}' }))
                .count();
            assert!(
                paren_pairs >= *min_paren_pairs,
                "case {idx} expected >= {min_paren_pairs} paren pairs, got {paren_pairs}"
            );
            assert!(
                brace_pairs >= *min_brace_pairs,
                "case {idx} expected >= {min_brace_pairs} brace pairs, got {brace_pairs}"
            );
        }

        let no_wrap = "if (a &&\n  b) {\n  ok();\n}";
        let (no_wrap_steps, no_wrap_buf) =
            plan_with_tab_size(no_wrap, LanguageId::Javascript, 2, &cfg, 42);
        assert_eq!(no_wrap_buf.text_string(), no_wrap);
        assert_eq!(
            no_wrap_steps
                .iter()
                .filter(|s| matches!(s.op, TypingOp::InsertPair { open: '(', close: ')' }))
                .count(),
            1
        );

        let typo_cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: true,
            arrow_corrections: true,
        };
        let target = "foo({\n  value: 1,\n  total: 2\n});";
        for seed in 1..=32 {
            let (_, buf) = plan_with_tab_size(target, LanguageId::Javascript, 2, &typo_cfg, seed);
            assert_eq!(
                buf.text_string(),
                target,
                "seed={seed} mismatch:\n{}",
                buf.text_string()
            );
        }
    }

    #[test]
    fn backspace_uses_tab_stops_when_trimming_auto_indent() {
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 512,
            allow_typos: false,
            arrow_corrections: false,
        };
        let target_dedent = "if (ok) {\n}";
        let (steps, buf) = plan_with_tab_size(target_dedent, LanguageId::Javascript, 4, &cfg, 3);
        assert_eq!(buf.text_string(), target_dedent);
        let backspaces = steps
            .iter()
            .filter(|s| matches!(s.op, TypingOp::Backspace { word: false }))
            .count();
        assert_eq!(backspaces, 1);

        let target_two_space = "if (ok) {\n  run();\n}";
        let (steps_2, buf_2) =
            plan_with_tab_size(target_two_space, LanguageId::Javascript, 4, &cfg, 3);
        assert_eq!(buf_2.text_string(), target_two_space);
        let backspaces_2 = steps_2
            .iter()
            .filter(|s| matches!(s.op, TypingOp::Backspace { word: false }))
            .count();
        assert_eq!(backspaces_2, 1);
    }

    #[test]
    fn set_speed_cpm_rescales_active_wait_and_remaining_steps() {
        let mut buf = EditorBuffer::from_raw_text("");
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 128,
            allow_typos: false,
            arrow_corrections: false,
        };
        let meta = TypingPlanMeta {
            tab_id: "tab-live-cpm".to_owned(),
            model_used: "test".to_owned(),
            fallback_from: None,
            difficulty: TaskDifficulty::Simple,
        };
        let mut session = TypingSession::start(
            &mut buf,
            0,
            "const alpha = 123;",
            LanguageId::Javascript,
            &cfg,
            true,
            meta,
        );
        let now = Instant::now();
        let slow_wait = match session.tick(&mut buf, now) {
            TypingTickOutcome::Progressed { next_wait } => next_wait,
            other => panic!("expected progressed outcome, got {other:?}"),
        };
        assert!(session.set_speed_cpm(512, now));
        let fast_wait = session.next_wait(now);
        assert!(fast_wait < slow_wait);
        let expected_fast = slow_wait.mul_f64(128.0 / 512.0);
        assert!(fast_wait.abs_diff(expected_fast) <= Duration::from_millis(1));

        let next_at = now + fast_wait;
        let step_wait_fast = match session.tick(&mut buf, next_at) {
            TypingTickOutcome::Progressed { next_wait } => next_wait,
            other => panic!("expected second progressed outcome, got {other:?}"),
        };
        assert!(session.set_speed_cpm(128, next_at));
        let step_wait_slow = session.next_wait(next_at);
        assert!(step_wait_slow > step_wait_fast);
    }

    #[test]
    fn set_speed_cpm_while_paused_rescales_remaining_wait_and_steps() {
        let mut buf = EditorBuffer::from_raw_text("");
        let cfg = AgentTypingConfig {
            enabled: true,
            speed_cpm: 256,
            allow_typos: false,
            arrow_corrections: false,
        };
        let meta = TypingPlanMeta {
            tab_id: "tab-paused-cpm".to_owned(),
            model_used: "test".to_owned(),
            fallback_from: None,
            difficulty: TaskDifficulty::Simple,
        };
        let mut session = TypingSession::start(
            &mut buf,
            0,
            "const beta = 456;",
            LanguageId::Javascript,
            &cfg,
            true,
            meta,
        );
        let now = Instant::now();
        let initial_wait = match session.tick(&mut buf, now) {
            TypingTickOutcome::Progressed { next_wait } => next_wait,
            other => panic!("expected progressed outcome, got {other:?}"),
        };
        assert!(session.toggle_pause(now));
        assert!(session.set_speed_cpm(2048, now));
        let paused_wait = session.next_wait(now);
        assert!(paused_wait < initial_wait);

        assert!(!session.toggle_pause(now));
        assert_eq!(session.next_wait(now), paused_wait);
        assert!(session.set_speed_cpm(128, now));
        let restored_wait = session.next_wait(now);
        assert!(restored_wait > initial_wait);

        let next_step_base = session.steps.front().map(|s| s.delay_ms).unwrap_or(0);
        let next_step_scaled = session.cadence.scale_pause_ms(next_step_base);
        assert!(next_step_scaled > next_step_base);
    }
}
