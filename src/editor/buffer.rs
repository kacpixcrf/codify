use crate::constants::editor::{
    EDIT_HISTORY_LIMIT, MAX_BRACKET_SCAN, TAB_SIZE, UNDO_COALESCE_MS, UNDO_HISTORY_LIMIT,
    indent_unit_for_tab_size, normalize_tab_size,
};
use crate::models::search::SelectionRange;
use ropey::Rope;
use std::collections::VecDeque;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMove {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
    PageUp(usize),
    PageDown(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditGroupKind {
    InsertChar,
    BackspaceChar,
    DeleteChar,
    Discrete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorSelection {
    pub cursor: usize,
    pub anchor: Option<usize>,
}

impl CursorSelection {
    pub fn range(self) -> Option<SelectionRange> {
        let anchor = self.anchor?;
        if anchor == self.cursor {
            return None;
        }
        Some(SelectionRange {
            start_char: anchor.min(self.cursor),
            end_char: anchor.max(self.cursor),
        })
    }

    pub fn bounds(self) -> (usize, usize) {
        match self.range() {
            Some(r) => (r.start_char, r.end_char),
            None => (self.cursor, self.cursor),
        }
    }
}

#[derive(Debug, Clone)]
struct UndoEntry {
    rope: Rope,
    cursor_char: usize,
    selection_anchor: Option<usize>,
    extra_cursors: Vec<CursorSelection>,
    recorded_at: Instant,
    group: EditGroupKind,
    state_id: u64,
}

#[derive(Debug, Clone)]
pub struct EditorBuffer {
    rope: Rope,
    line_ending: LineEnding,
    cursor_char: usize,
    selection_anchor: Option<usize>,
    extra_cursors: Vec<CursorSelection>,
    preferred_col: Option<usize>,
    tab_size: usize,
    revision: u64,
    state_id: u64,
    clean_state_id: u64,
    next_state_id: u64,
    last_edit_cursor: Option<usize>,
    undo_stack: VecDeque<UndoEntry>,
    redo_stack: VecDeque<UndoEntry>,
    edit_history: VecDeque<(u64, usize)>,
    max_cols_cache: Option<(u64, usize)>,
}

impl EditorBuffer {
    pub fn from_raw_text(raw: &str) -> Self {
        let line_ending = if raw.contains("\r\n") {
            LineEnding::CrLf
        } else {
            LineEnding::Lf
        };
        let normalized = raw.replace("\r\n", "\n");
        Self {
            rope: Rope::from_str(&normalized),
            line_ending,
            cursor_char: 0,
            selection_anchor: None,
            extra_cursors: Vec::new(),
            preferred_col: None,
            tab_size: TAB_SIZE,
            revision: 0,
            state_id: 0,
            clean_state_id: 0,
            next_state_id: 1,
            last_edit_cursor: None,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            edit_history: VecDeque::new(),
            max_cols_cache: None,
        }
    }

    pub fn empty() -> Self {
        Self::from_raw_text("")
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn tab_size(&self) -> usize {
        self.tab_size
    }

    pub fn set_tab_size(&mut self, tab_size: usize) {
        self.tab_size = normalize_tab_size(tab_size);
    }

    fn indent_unit(&self) -> &'static str {
        indent_unit_for_tab_size(self.tab_size)
    }

    fn visual_col_on_line(&self, line_idx: usize, char_col: usize) -> usize {
        let tab_w = self.tab_size.max(1);
        let mut visual = 0usize;
        for ch in self.line_text(line_idx).chars().take(char_col) {
            if ch == '\t' {
                visual += tab_w - (visual % tab_w);
            } else {
                visual += 1;
            }
        }
        visual
    }

    fn backspace_start_for_cursor(&self, cursor: usize, word: bool, tab_stops: bool) -> usize {
        if cursor == 0 {
            return 0;
        }
        if word {
            return self.previous_word_boundary(cursor);
        }
        if tab_stops {
            let (line_idx, col) = self.char_to_line_col(cursor);
            let tab_w = self.tab_size.max(1);
            if col > 0
                && col.is_multiple_of(tab_w)
                && self
                    .line_text(line_idx)
                    .chars()
                    .take(col)
                    .all(|ch| ch == ' ')
            {
                return cursor - tab_w;
            }
        }
        cursor - 1
    }

    pub fn text_string(&self) -> String {
        self.rope.to_string()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn toggle_line_ending(&mut self) {
        self.line_ending = match self.line_ending {
            LineEnding::Lf => LineEnding::CrLf,
            LineEnding::CrLf => LineEnding::Lf,
        };
        self.state_id = self.next_state_id;
        self.next_state_id += 1;
    }

    pub fn has_extra_cursors(&self) -> bool {
        !self.extra_cursors.is_empty()
    }

    pub fn cursor_count(&self) -> usize {
        1 + self.extra_cursors.len()
    }

    pub fn clear_extra_cursors(&mut self) -> bool {
        if self.extra_cursors.is_empty() {
            return false;
        }
        self.extra_cursors.clear();
        true
    }

    pub fn all_cursors(&self) -> Vec<CursorSelection> {
        let mut all = Vec::with_capacity(1 + self.extra_cursors.len());
        all.push(CursorSelection {
            cursor: self.cursor_char,
            anchor: self.selection_anchor,
        });
        all.extend_from_slice(&self.extra_cursors);
        normalize_cursors(&mut all, self.rope.len_chars());
        all
    }

    pub fn all_selections(&self) -> Vec<SelectionRange> {
        self.all_cursors()
            .into_iter()
            .filter_map(CursorSelection::range)
            .collect()
    }

    pub fn total_selected_chars(&self) -> usize {
        self.all_selections()
            .into_iter()
            .map(|r| r.end_char.saturating_sub(r.start_char))
            .sum()
    }

    pub fn goto_line_col(&mut self, line_1_based: usize, col_1_based: usize) {
        let line_idx = line_1_based
            .saturating_sub(1)
            .min(self.line_count().saturating_sub(1));
        let col_idx = col_1_based.saturating_sub(1);
        let pos = self.line_col_to_char(line_idx, col_idx);
        self.set_cursor(pos, false);
    }

    pub fn add_next_occurrence(&mut self) -> bool {
        let Some(primary_range) = self.selection_range() else {
            self.select_word_near_cursor();
            return self.selection_range().is_some();
        };
        let query = self
            .rope
            .slice(primary_range.start_char..primary_range.end_char)
            .to_string();
        if query.is_empty() {
            return false;
        }
        let query_chars = query.chars().count();
        let existing = self.all_cursors();
        let existing_ranges: Vec<(usize, usize)> =
            existing.iter().map(|c| c.bounds()).collect();
        let search_start_char = primary_range.end_char;
        let full_text = self.text_string();
        let search_start_byte = char_to_byte_idx(&full_text, search_start_char);

        let found_char = find_next_non_overlapping_match(
            &full_text,
            &query,
            query_chars,
            search_start_byte,
            &existing_ranges,
        );
        let Some((match_start, match_end)) = found_char else {
            return false;
        };

        let mut next_cursors = existing;
        next_cursors.push(CursorSelection {
            cursor: match_end,
            anchor: Some(match_start),
        });
        self.apply_cursors(next_cursors, Some((match_start, match_end)));
        self.preferred_col = None;
        self.last_edit_cursor = None;
        true
    }

    fn apply_cursors(
        &mut self,
        mut cursors: Vec<CursorSelection>,
        preferred_primary_bounds: Option<(usize, usize)>,
    ) {
        let max_len = self.rope.len_chars();
        normalize_cursors(&mut cursors, max_len);
        if cursors.is_empty() {
            self.cursor_char = 0;
            self.selection_anchor = None;
            self.extra_cursors.clear();
            return;
        }
        let primary_idx = preferred_primary_bounds
            .and_then(|target| cursors.iter().position(|c| c.bounds() == target))
            .unwrap_or(cursors.len() - 1);
        let primary = cursors.remove(primary_idx);
        self.cursor_char = primary.cursor;
        self.selection_anchor = primary.anchor;
        self.extra_cursors = cursors;
    }

    pub fn export_for_save(&self) -> String {
        let text = self.rope.to_string();
        match self.line_ending {
            LineEnding::Lf => text,
            LineEnding::CrLf => text.replace('\n', "\r\n"),
        }
    }

    pub fn mark_saved(&mut self) {
        self.clean_state_id = self.state_id;
    }

    pub fn is_dirty(&self) -> bool {
        self.state_id != self.clean_state_id
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn earliest_dirty_line_since(&self, prev_revision: u64) -> Option<usize> {
        if self.revision == prev_revision {
            return None;
        }
        if self.revision < prev_revision
            || self
                .edit_history
                .front()
                .is_none_or(|&(first_rev, _)| first_rev > prev_revision + 1)
        {
            return Some(0);
        }
        self.edit_history
            .iter()
            .filter(|&&(rev, _)| rev > prev_revision)
            .map(|&(_, line)| line)
            .min()
            .or(Some(0))
    }

    pub fn max_visual_cols(&mut self) -> usize {
        if let Some((rev, cols)) = self.max_cols_cache
            && rev == self.revision
        {
            return cols;
        }
        let mut max_cols = 0usize;
        for line in self.rope.lines() {
            max_cols = max_cols.max(rope_slice_visual_cols(&line, usize::MAX));
        }
        self.max_cols_cache = Some((self.revision, max_cols));
        max_cols
    }

    pub fn line_visual_col(&self, line_idx: usize, char_col: usize) -> usize {
        if line_idx >= self.rope.len_lines() {
            return 0;
        }
        rope_slice_visual_cols(&self.rope.line(line_idx), char_col)
    }

    pub fn line_char_col_at_visual(
        &self,
        line_idx: usize,
        target_visual: f32,
        floor_glyph: bool,
    ) -> usize {
        if line_idx >= self.rope.len_lines() {
            return 0;
        }
        let mut visual = 0.0_f32;
        let mut chars_count = 0usize;
        for ch in self.rope.line(line_idx).chars() {
            if ch == '\n' || ch == '\r' {
                break;
            }
            let w = if ch == '\t' { TAB_SIZE as f32 } else { 1.0 };
            let threshold = if floor_glyph {
                visual + w
            } else {
                visual + w * 0.5
            };
            if target_visual < threshold {
                return chars_count;
            }
            visual += w;
            chars_count += 1;
        }
        chars_count
    }

    pub fn append_line_text_to(&self, line_idx: usize, out: &mut String) {
        out.clear();
        if line_idx >= self.rope.len_lines() {
            return;
        }
        for chunk in self.rope.line(line_idx).chunks() {
            out.push_str(chunk);
        }
        while out.ends_with('\n') || out.ends_with('\r') {
            out.pop();
        }
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines().max(1)
    }

    pub fn line_text(&self, line_idx: usize) -> String {
        if line_idx >= self.rope.len_lines() {
            return String::new();
        }
        let slice = self.rope.line(line_idx);
        let mut s = slice.to_string();
        while s.ends_with('\n') || s.ends_with('\r') {
            s.pop();
        }
        s
    }

    pub fn cursor_char(&self) -> usize {
        self.cursor_char
    }

    pub fn selection_anchor(&self) -> Option<usize> {
        self.selection_anchor
    }

    pub fn prev_char(&self) -> Option<char> {
        if self.cursor_char == 0 {
            return None;
        }
        Some(self.rope.char(self.cursor_char - 1))
    }

    pub fn next_char(&self) -> Option<char> {
        if self.cursor_char >= self.rope.len_chars() {
            return None;
        }
        Some(self.rope.char(self.cursor_char))
    }


    pub fn current_line_prefix_at_cursor(&self) -> (usize, String) {
        let (line_idx, col) = self.cursor_line_col();
        let line_start = self.rope.line_to_char(line_idx);
        let prefix: String = self.line_text(line_idx).chars().take(col).collect();
        (line_start, prefix)
    }

    pub fn current_line_suffix_at_cursor(&self) -> String {
        let (line_idx, col) = self.cursor_line_col();
        self.line_text(line_idx).chars().skip(col).collect()
    }


    pub fn cursor_line_col(&self) -> (usize, usize) {
        self.char_to_line_col(self.cursor_char)
    }

    pub fn char_to_line_col(&self, char_idx: usize) -> (usize, usize) {
        let clamped = char_idx.min(self.rope.len_chars());
        let line = self.rope.char_to_line(clamped);
        let line_start = self.rope.line_to_char(line);
        (line, clamped.saturating_sub(line_start))
    }

    pub fn line_col_to_char(&self, line: usize, col: usize) -> usize {
        if self.rope.len_lines() == 0 {
            return 0;
        }
        let clamped_line = line.min(self.rope.len_lines().saturating_sub(1));
        let line_start = self.rope.line_to_char(clamped_line);
        let line_len = self.line_visible_len(clamped_line);
        line_start + col.min(line_len)
    }

    pub fn line_visible_len(&self, line: usize) -> usize {
        if line >= self.rope.len_lines() {
            return 0;
        }
        let slice = self.rope.line(line);
        let mut len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len -= 1;
        }
        if len > 0 && slice.char(len - 1) == '\r' {
            len -= 1;
        }
        len
    }

    pub fn selection_range(&self) -> Option<SelectionRange> {
        let anchor = self.selection_anchor?;
        if anchor == self.cursor_char {
            return None;
        }
        Some(SelectionRange {
            start_char: anchor.min(self.cursor_char),
            end_char: anchor.max(self.cursor_char),
        })
    }

    pub fn selected_text(&self) -> String {
        match self.selection_range() {
            Some(range) => self.rope.slice(range.start_char..range.end_char).to_string(),
            None => String::new(),
        }
    }

    pub fn set_cursor(&mut self, char_idx: usize, extend_selection: bool) {
        self.extra_cursors.clear();
        let clamped = char_idx.min(self.rope.len_chars());
        if extend_selection {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some(self.cursor_char);
            }
        } else {
            self.selection_anchor = None;
        }
        self.cursor_char = clamped;
        self.preferred_col = None;
        self.last_edit_cursor = None;
    }

    pub fn select_all(&mut self) {
        self.extra_cursors.clear();
        self.selection_anchor = Some(0);
        self.cursor_char = self.rope.len_chars();
        self.preferred_col = None;
        self.last_edit_cursor = None;
    }

    pub fn select_range(&mut self, start_char: usize, end_char: usize) {
        self.extra_cursors.clear();
        let max_len = self.rope.len_chars();
        let start = start_char.min(max_len);
        let end = end_char.min(max_len);
        self.selection_anchor = Some(start);
        self.cursor_char = end;
        self.preferred_col = None;
        self.last_edit_cursor = None;
    }

    pub fn word_bounds_at(&self, char_idx: usize) -> Option<(usize, usize)> {
        let len = self.rope.len_chars();
        if char_idx >= len {
            return None;
        }
        let ch = self.rope.char(char_idx);
        if ch == '\n' || ch == '\r' {
            return None;
        }
        if is_word_char(ch) {
            let mut start = char_idx;
            while start > 0 && is_word_char(self.rope.char(start - 1)) {
                start -= 1;
            }
            let mut end = char_idx + 1;
            while end < len && is_word_char(self.rope.char(end)) {
                end += 1;
            }
            Some((start, end))
        } else if matches!(ch, ' ' | '\t') {
            let mut start = char_idx;
            while start > 0 && matches!(self.rope.char(start - 1), ' ' | '\t') {
                start -= 1;
            }
            let mut end = char_idx + 1;
            while end < len && matches!(self.rope.char(end), ' ' | '\t') {
                end += 1;
            }
            Some((start, end))
        } else {
            Some((char_idx, (char_idx + 1).min(len)))
        }
    }

    pub fn select_word_at(&mut self, char_idx: usize) {
        if let Some((start, end)) = self.word_bounds_at(char_idx) {
            self.select_range(start, end);
        } else {
            self.set_cursor(char_idx.min(self.rope.len_chars()), false);
        }
    }

    pub fn select_word_near_cursor(&mut self) {
        let len = self.rope.len_chars();
        if len == 0 {
            return;
        }
        let idx = self.cursor_char;
        if idx < len && is_word_char(self.rope.char(idx)) {
            self.select_word_at(idx);
        } else if idx > 0 && is_word_char(self.rope.char(idx - 1)) {
            self.select_word_at(idx - 1);
        } else {
            self.select_word_at(idx.min(len.saturating_sub(1)));
        }
    }

    pub fn select_line(&mut self, line_idx: usize) {
        self.select_line_range(line_idx, line_idx);
    }

    pub fn select_line_range(&mut self, from_line: usize, to_line: usize) {
        let line_count = self.line_count();
        if line_count == 0 {
            return;
        }
        let anchor_line = from_line.min(line_count - 1);
        let active_line = to_line.min(line_count - 1);
        let line_end = |line: usize| {
            if line + 1 < line_count {
                self.rope.line_to_char(line + 1)
            } else {
                self.rope.len_chars()
            }
        };
        if active_line >= anchor_line {
            let start = self.rope.line_to_char(anchor_line);
            let end = line_end(active_line);
            self.select_range(start, end);
        } else {
            let anchor = line_end(anchor_line);
            let active = self.rope.line_to_char(active_line);
            self.select_range(anchor, active);
        }
    }

    pub fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let normalized = text.replace("\r\n", "\n");
        if !self.extra_cursors.is_empty() {
            self.record_undo(EditGroupKind::Discrete);
            let cursors = self.all_cursors();
            let pieces = vec![normalized; cursors.len()];
            self.apply_multi_replacements(&cursors, &pieces, None);
            return;
        }
        let group = if normalized.chars().count() == 1 && normalized != "\n" {
            EditGroupKind::InsertChar
        } else {
            EditGroupKind::Discrete
        };
        self.record_undo(group);

        let insert_at = self.remove_active_selection_internal();
        let dirty_line = self.rope.char_to_line(insert_at);
        let inserted_chars = normalized.chars().count();
        self.rope.insert(insert_at, &normalized);
        self.cursor_char = insert_at + inserted_chars;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.last_edit_cursor = if group == EditGroupKind::InsertChar {
            Some(self.cursor_char)
        } else {
            None
        };
        self.bump_revision_from(dirty_line);
    }

    pub fn paste_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let normalized = text.replace("\r\n", "\n");
        if self.extra_cursors.is_empty() {
            self.insert_text(&normalized);
            return;
        }
        let cursors = self.all_cursors();
        let lines: Vec<&str> = normalized.split('\n').collect();
        let pieces: Vec<String> = if lines.len() == cursors.len() {
            lines.into_iter().map(ToOwned::to_owned).collect()
        } else {
            vec![normalized; cursors.len()]
        };
        self.record_undo(EditGroupKind::Discrete);
        self.apply_multi_replacements(&cursors, &pieces, None);
    }

    pub fn insert_newline_with_indent(&mut self) {
        if !self.extra_cursors.is_empty() {
            self.record_undo(EditGroupKind::Discrete);
            let cursors = self.all_cursors();
            let pieces: Vec<String> = cursors
                .iter()
                .map(|c| {
                    let (start, _) = c.bounds();
                    self.newline_indent_string_at(start)
                })
                .collect();
            self.apply_multi_replacements(&cursors, &pieces, None);
            return;
        }
        self.record_undo(EditGroupKind::Discrete);
        let insert_at = self.remove_active_selection_internal();
        let line_idx = self.rope.char_to_line(insert_at);
        let insertion = self.newline_indent_string_at(insert_at);
        let inserted_chars = insertion.chars().count();
        self.rope.insert(insert_at, &insertion);
        self.cursor_char = insert_at + inserted_chars;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(line_idx);
    }

    fn newline_indent_string_at(&self, insert_at: usize) -> String {
        let (line_idx, col) = self.char_to_line_col(insert_at);
        let line = self.line_text(line_idx);
        let leading_ws: String = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let prefix: String = line.chars().take(col).collect();
        let trimmed = prefix.trim_end();
        let extra = if trimmed.ends_with('{') || trimmed.ends_with('[') || trimmed.ends_with('(') {
            self.indent_unit()
        } else {
            ""
        };
        format!("\n{leading_ws}{extra}")
    }

    pub fn insert_newline_split_pair(&mut self) {
        let indent_unit = self.indent_unit();
        if !self.extra_cursors.is_empty() {
            self.record_undo(EditGroupKind::Discrete);
            let cursors = self.all_cursors();
            let mut pieces = Vec::with_capacity(cursors.len());
            let mut cursor_offsets = Vec::with_capacity(cursors.len());
            for c in &cursors {
                let (start, _) = c.bounds();
                let (line_idx, _) = self.char_to_line_col(start);
                let leading_ws: String = self
                    .line_text(line_idx)
                    .chars()
                    .take_while(|ch| *ch == ' ' || *ch == '\t')
                    .collect();
                let middle = format!("\n{leading_ws}{indent_unit}");
                let closing = format!("\n{leading_ws}");
                cursor_offsets.push(middle.chars().count());
                pieces.push(format!("{middle}{closing}"));
            }
            self.apply_multi_replacements(&cursors, &pieces, Some(&cursor_offsets));
            return;
        }
        self.record_undo(EditGroupKind::Discrete);
        let insert_at = self.remove_active_selection_internal();
        let (line_idx, _) = self.char_to_line_col(insert_at);
        let leading_ws: String = self
            .line_text(line_idx)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let middle = format!("\n{}{}", leading_ws, indent_unit);
        let closing = format!("\n{}", leading_ws);
        let full = format!("{}{}", middle, closing);
        let middle_chars = middle.chars().count();
        self.rope.insert(insert_at, &full);
        self.cursor_char = insert_at + middle_chars;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(line_idx);
    }

    pub fn insert_pair(&mut self, open: char, close: char) {
        if !self.extra_cursors.is_empty() {
            self.record_undo(EditGroupKind::Discrete);
            let cursors = self.all_cursors();
            let mut pieces = Vec::with_capacity(cursors.len());
            let mut cursor_offsets = Vec::with_capacity(cursors.len());
            for c in &cursors {
                if let Some(range) = c.range() {
                    let selected = self
                        .rope
                        .slice(range.start_char..range.end_char)
                        .to_string();
                    cursor_offsets.push(1 + selected.chars().count());
                    pieces.push(format!("{open}{selected}{close}"));
                } else {
                    cursor_offsets.push(1);
                    pieces.push(format!("{open}{close}"));
                }
            }
            let primary_sel = self.selection_range().is_some();
            self.apply_multi_replacements(&cursors, &pieces, Some(&cursor_offsets));
            if primary_sel {
                let mut wrapped = self.all_cursors();
                for (dest, orig) in wrapped.iter_mut().zip(cursors.iter()) {
                    if let Some(range) = orig.range() {
                        let len = range.end_char - range.start_char;
                        dest.anchor = Some(dest.cursor.saturating_sub(len));
                    }
                }
                self.apply_cursors(wrapped, None);
            }
            return;
        }
        self.record_undo(EditGroupKind::Discrete);
        if let Some(range) = self.selection_range() {
            let dirty_line = self.rope.char_to_line(range.start_char);
            let mut open_buf = [0u8; 4];
            let mut close_buf = [0u8; 4];
            let open_str = open.encode_utf8(&mut open_buf);
            let close_str = close.encode_utf8(&mut close_buf);
            self.rope.insert(range.end_char, close_str);
            self.rope.insert(range.start_char, open_str);
            self.selection_anchor = Some(range.start_char + 1);
            self.cursor_char = range.end_char + 1;
            self.preferred_col = None;
            self.bump_revision_from(dirty_line);
            return;
        }
        let pair = format!("{open}{close}");
        let pos = self.cursor_char;
        let dirty_line = self.rope.char_to_line(pos);
        self.rope.insert(pos, &pair);
        self.cursor_char = pos + 1;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(dirty_line);
    }

    pub fn skip_closing_char(&mut self, expected: char) -> bool {
        if !self.extra_cursors.is_empty() {
            let cursors = self.all_cursors();
            let all_match = cursors.iter().all(|c| {
                c.range().is_none()
                    && c.cursor < self.rope.len_chars()
                    && self.rope.char(c.cursor) == expected
            });
            if !all_match {
                return false;
            }
            let next: Vec<CursorSelection> = cursors
                .into_iter()
                .map(|c| CursorSelection {
                    cursor: c.cursor + 1,
                    anchor: None,
                })
                .collect();
            self.apply_cursors(next, None);
            self.preferred_col = None;
            self.last_edit_cursor = None;
            return true;
        }
        if self.selection_range().is_none() && self.next_char() == Some(expected) {
            self.cursor_char += 1;
            self.preferred_col = None;
            self.last_edit_cursor = None;
            return true;
        }
        false
    }

    pub fn backspace_pair(&mut self) {
        if !self.extra_cursors.is_empty() {
            self.backspace(false);
            return;
        }
        if self.cursor_char == 0 || self.cursor_char >= self.rope.len_chars() {
            self.backspace(false);
            return;
        }
        self.record_undo(EditGroupKind::Discrete);
        let start = self.cursor_char - 1;
        let dirty_line = self.rope.char_to_line(start);
        self.rope.remove(start..self.cursor_char + 1);
        self.cursor_char = start;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(dirty_line);
    }

    fn apply_multi_replacements(
        &mut self,
        cursors: &[CursorSelection],
        pieces: &[String],
        cursor_offsets: Option<&[usize]>,
    ) {
        let mut offset = 0isize;
        let mut earliest_dirty = self.rope.len_lines().saturating_sub(1);
        let mut next_cursors = Vec::with_capacity(cursors.len());

        for (idx, cursor) in cursors.iter().enumerate() {
            let (raw_start, raw_end) = cursor.bounds();
            let adj_start = (raw_start as isize + offset).max(0) as usize;
            let adj_end = (raw_end as isize + offset).max(adj_start as isize) as usize;
            let max_len = self.rope.len_chars();
            let clamped_start = adj_start.min(max_len);
            let clamped_end = adj_end.min(max_len);
            let dirty_line = self.rope.char_to_line(clamped_start);
            earliest_dirty = earliest_dirty.min(dirty_line);

            if clamped_end > clamped_start {
                self.rope.remove(clamped_start..clamped_end);
            }
            let piece = &pieces[idx];
            let piece_chars = piece.chars().count();
            if !piece.is_empty() {
                self.rope.insert(clamped_start, piece);
            }
            let rel_cursor = cursor_offsets
                .and_then(|o| o.get(idx).copied())
                .unwrap_or(piece_chars);
            next_cursors.push(CursorSelection {
                cursor: clamped_start + rel_cursor,
                anchor: None,
            });
            offset += piece_chars as isize - (clamped_end as isize - clamped_start as isize);
        }

        self.apply_cursors(next_cursors, None);
        self.preferred_col = None;
        self.last_edit_cursor = None;
        self.bump_revision_from(earliest_dirty);
    }

    pub fn insert_line_below(&mut self) {
        self.record_undo(EditGroupKind::Discrete);
        let (line_idx, _) = self.cursor_line_col();
        let line = self.line_text(line_idx);
        let line_end = self.rope.line_to_char(line_idx) + line.chars().count();
        let leading_ws: String = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let trimmed = line.trim_end();
        let extra = if trimmed.ends_with('{') || trimmed.ends_with('[') || trimmed.ends_with('(') {
            self.indent_unit()
        } else {
            ""
        };
        let insertion = format!("\n{}{}", leading_ws, extra);
        let inserted_chars = insertion.chars().count();
        self.rope.insert(line_end, &insertion);
        self.cursor_char = line_end + inserted_chars;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(line_idx);
    }

    pub fn insert_line_above(&mut self) {
        self.record_undo(EditGroupKind::Discrete);
        let (line_idx, _) = self.cursor_line_col();
        let line = self.line_text(line_idx);
        let line_start = self.rope.line_to_char(line_idx);
        let leading_ws: String = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let ws_len = leading_ws.chars().count();
        let insertion = format!("{leading_ws}\n");
        self.rope.insert(line_start, &insertion);
        self.cursor_char = line_start + ws_len;
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(line_idx);
    }

    pub fn move_lines(&mut self, down: bool) {
        let total_lines = self.line_count();
        let has_trailing_nl =
            self.rope.len_chars() > 0 && self.rope.char(self.rope.len_chars() - 1) == '\n';
        let effective_lines = if has_trailing_nl {
            total_lines.saturating_sub(1)
        } else {
            total_lines
        };
        if effective_lines <= 1 {
            return;
        }

        let (start_line, end_line) = self.target_line_span();
        if end_line >= effective_lines
            || (!down && start_line == 0)
            || (down && end_line + 1 >= effective_lines)
        {
            return;
        }
        let cursor_rel = self.cursor_char as isize;
        let anchor_rel = self.selection_anchor.map(|a| a as isize);
        let neighbor_line = if down { end_line + 1 } else { start_line - 1 };
        let neighbor_span_chars = self.line_text(neighbor_line).chars().count() as isize + 1;

        self.record_undo(EditGroupKind::Discrete);
        let mut lines: Vec<String> = (0..effective_lines).map(|i| self.line_text(i)).collect();
        if down {
            let moved = lines.remove(end_line + 1);
            lines.insert(start_line, moved);
        } else {
            let moved = lines.remove(start_line - 1);
            lines.insert(end_line, moved);
        }
        let delta = if down {
            neighbor_span_chars
        } else {
            -neighbor_span_chars
        };

        let mut joined = lines.join("\n");
        if has_trailing_nl {
            joined.push('\n');
        }
        self.rope = Rope::from_str(&joined);
        let max_len = self.rope.len_chars();
        self.cursor_char = (cursor_rel + delta).clamp(0, max_len as isize) as usize;
        self.selection_anchor =
            anchor_rel.map(|a| (a + delta).clamp(0, max_len as isize) as usize);
        self.preferred_col = None;
        let dirty_line = if down { start_line } else { start_line - 1 };
        self.bump_revision_from(dirty_line);
    }

    pub fn duplicate_lines(&mut self, down: bool) {
        let has_trailing_nl =
            self.rope.len_chars() > 0 && self.rope.char(self.rope.len_chars() - 1) == '\n';
        let (start_line, end_line) = self.target_line_span();
        let line_count = self.line_count();
        if start_line >= line_count {
            return;
        }
        let end_line = end_line.min(line_count - 1);
        let span_start = self.rope.line_to_char(start_line);
        let span_end = if end_line + 1 < line_count {
            self.rope.line_to_char(end_line + 1)
        } else {
            self.rope.len_chars()
        };
        let block = self.rope.slice(span_start..span_end).to_string();
        let needs_leading_nl = !block.ends_with('\n');
        let insertion = if needs_leading_nl && !has_trailing_nl {
            format!("\n{block}")
        } else {
            block
        };
        let inserted_chars = insertion.chars().count();
        self.record_undo(EditGroupKind::Discrete);
        self.extra_cursors.clear();
        self.rope.insert(span_end, &insertion);
        if down {
            self.cursor_char = (self.cursor_char + inserted_chars).min(self.rope.len_chars());
            self.selection_anchor = self
                .selection_anchor
                .map(|a| (a + inserted_chars).min(self.rope.len_chars()));
        }
        self.preferred_col = None;
        self.bump_revision_from(start_line);
    }

    pub fn toggle_line_comment(&mut self, prefix: &str, suffix: &str) {
        let (start_line, end_line) = self.target_line_span();
        let line_indices: Vec<usize> = (start_line..=end_line)
            .filter(|&i| !self.line_text(i).trim().is_empty())
            .collect();
        let targets = if line_indices.is_empty() {
            vec![start_line]
        } else {
            line_indices
        };

        let all_commented = targets.iter().all(|&i| {
            let text = self.line_text(i);
            let trimmed = text.trim_start();
            if !trimmed.starts_with(prefix) {
                return false;
            }
            if suffix.is_empty() {
                true
            } else {
                trimmed.trim_end().ends_with(suffix)
            }
        });

        self.record_undo(EditGroupKind::Discrete);
        let min_indent = targets
            .iter()
            .map(|&i| {
                self.line_text(i)
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .count()
            })
            .min()
            .unwrap_or(0);

        let prefix_chars = prefix.chars().count();
        let suffix_chars = suffix.chars().count();
        let mut cursor_pos = self.cursor_char;
        let mut anchor_pos = self.selection_anchor;

        for &line in targets.iter().rev() {
            let text = self.line_text(line);
            let line_start = self.rope.line_to_char(line);
            let old_len = text.chars().count();
            if all_commented {
                let ws_chars = text
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .count();
                if !suffix.is_empty() {
                    let prefix_removed_end = ws_chars + prefix_chars;
                    let after_ws: String = text.chars().skip(ws_chars).collect();
                    let body_after_prefix = after_ws.strip_prefix(prefix).unwrap_or(&after_ws);
                    let space_after_prefix = usize::from(body_after_prefix.starts_with(' '));
                    let trimmed_end = body_after_prefix.trim_end();
                    if let Some(before_suffix) = trimmed_end.strip_suffix(suffix) {
                        let space_before_suffix = usize::from(before_suffix.ends_with(' '));
                        let trailing_ws_chars = body_after_prefix.chars().count()
                            - trimmed_end.chars().count();
                        let suffix_end = line_start + old_len - trailing_ws_chars;
                        let suffix_start = suffix_end - suffix_chars - space_before_suffix;
                        self.rope.remove(suffix_start..suffix_end);
                        cursor_pos =
                            adjust_pos_after_remove(cursor_pos, suffix_start, suffix_end);
                        if let Some(a) = anchor_pos {
                            anchor_pos =
                                Some(adjust_pos_after_remove(a, suffix_start, suffix_end));
                        }
                    }
                    let rem_start = line_start + ws_chars;
                    let rem_end = line_start + prefix_removed_end + space_after_prefix;
                    self.rope.remove(rem_start..rem_end);
                    cursor_pos = adjust_pos_after_remove(cursor_pos, rem_start, rem_end);
                    if let Some(a) = anchor_pos {
                        anchor_pos = Some(adjust_pos_after_remove(a, rem_start, rem_end));
                    }
                } else {
                    let after_ws: String = text.chars().skip(ws_chars).collect();
                    let body = after_ws.strip_prefix(prefix).unwrap_or(&after_ws);
                    let space_after = usize::from(body.starts_with(' '));
                    let rem_start = line_start + ws_chars;
                    let rem_end = rem_start + prefix_chars + space_after;
                    self.rope.remove(rem_start..rem_end);
                    cursor_pos = adjust_pos_after_remove(cursor_pos, rem_start, rem_end);
                    if let Some(a) = anchor_pos {
                        anchor_pos = Some(adjust_pos_after_remove(a, rem_start, rem_end));
                    }
                }
            } else {
                let insert_col = min_indent.min(old_len);
                let prefix_at = line_start + insert_col;
                let prefix_str = format!("{prefix} ");
                let prefix_ins = prefix_chars + 1;
                self.rope.insert(prefix_at, &prefix_str);
                if cursor_pos >= prefix_at {
                    cursor_pos += prefix_ins;
                }
                if let Some(a) = anchor_pos
                    && a >= prefix_at
                {
                    anchor_pos = Some(a + prefix_ins);
                }

                if !suffix.is_empty() {
                    let suffix_at = line_start + old_len + prefix_ins;
                    let suffix_str = format!(" {suffix}");
                    let suffix_ins = suffix_chars + 1;
                    self.rope.insert(suffix_at, &suffix_str);
                    if cursor_pos > suffix_at {
                        cursor_pos += suffix_ins;
                    }
                    if let Some(a) = anchor_pos
                        && a > suffix_at
                    {
                        anchor_pos = Some(a + suffix_ins);
                    }
                }
            }
        }

        let max_len = self.rope.len_chars();
        self.cursor_char = cursor_pos.min(max_len);
        self.selection_anchor = anchor_pos.map(|a| a.min(max_len));
        self.preferred_col = None;
        let dirty_line = targets.iter().copied().min().unwrap_or(start_line);
        self.bump_revision_from(dirty_line);
    }

    pub fn current_line_for_clipboard(&mut self, cut: bool) -> String {
        let (line_idx, _) = self.cursor_line_col();
        let start = self.rope.line_to_char(line_idx);
        let end = if line_idx + 1 < self.line_count() {
            self.rope.line_to_char(line_idx + 1)
        } else {
            self.rope.len_chars()
        };
        let mut copied = self.rope.slice(start..end).to_string();
        if !copied.ends_with('\n') {
            copied.push('\n');
        }
        let can_cut_empty_trailing =
            end == start && line_idx > 0 && start > 0 && self.rope.char(start - 1) == '\n';
        if cut && (end > start || can_cut_empty_trailing) {
            self.record_undo(EditGroupKind::Discrete);
            let remove_start = if line_idx + 1 >= self.line_count()
                && start > 0
                && self.rope.char(start - 1) == '\n'
            {
                start - 1
            } else {
                start
            };
            let dirty_line = self.rope.char_to_line(remove_start);
            self.rope.remove(remove_start..end);
            self.cursor_char = remove_start.min(self.rope.len_chars());
            self.selection_anchor = None;
            self.preferred_col = None;
            self.bump_revision_from(dirty_line);
        }
        copied
    }

    pub fn backspace(&mut self, word: bool) {
        self.backspace_internal(word, false);
    }

    pub fn backspace_with_tab_stops(&mut self, word: bool) {
        self.backspace_internal(word, true);
    }

    fn backspace_internal(&mut self, word: bool, tab_stops: bool) {
        if !self.extra_cursors.is_empty() {
            let cursors = self.all_cursors();
            let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(cursors.len());
            for c in &cursors {
                if let Some(r) = c.range() {
                    ranges.push((r.start_char, r.end_char));
                } else if c.cursor > 0 {
                    let start = self.backspace_start_for_cursor(c.cursor, word, tab_stops);
                    ranges.push((start, c.cursor));
                } else {
                    ranges.push((0, 0));
                }
            }
            if ranges.iter().all(|(s, e)| s == e) {
                return;
            }
            self.record_undo(EditGroupKind::Discrete);
            self.apply_multi_removals(&ranges);
            return;
        }
        if self.selection_range().is_some() {
            self.record_undo(EditGroupKind::Discrete);
            let removed_at = self.remove_active_selection_internal();
            let dirty_line = self.rope.char_to_line(removed_at);
            self.cursor_char = removed_at;
            self.selection_anchor = None;
            self.preferred_col = None;
            self.last_edit_cursor = None;
            self.bump_revision_from(dirty_line);
            return;
        }
        if self.cursor_char == 0 {
            return;
        }
        let start = self.backspace_start_for_cursor(self.cursor_char, word, tab_stops);
        let group = if word || self.cursor_char - start > 1 {
            EditGroupKind::Discrete
        } else {
            EditGroupKind::BackspaceChar
        };
        self.record_undo(group);
        let dirty_line = self.rope.char_to_line(start);
        self.rope.remove(start..self.cursor_char);
        self.cursor_char = start;
        self.preferred_col = None;
        self.last_edit_cursor = if group == EditGroupKind::BackspaceChar {
            Some(self.cursor_char)
        } else {
            None
        };
        self.bump_revision_from(dirty_line);
    }

    pub fn delete_forward(&mut self, word: bool) {
        if !self.extra_cursors.is_empty() {
            let len = self.rope.len_chars();
            let cursors = self.all_cursors();
            let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(cursors.len());
            for c in &cursors {
                if let Some(r) = c.range() {
                    ranges.push((r.start_char, r.end_char));
                } else if c.cursor < len {
                    let end = if word {
                        self.next_word_boundary(c.cursor)
                    } else {
                        c.cursor + 1
                    };
                    ranges.push((c.cursor, end));
                } else {
                    ranges.push((len, len));
                }
            }
            if ranges.iter().all(|(s, e)| s == e) {
                return;
            }
            self.record_undo(EditGroupKind::Discrete);
            self.apply_multi_removals(&ranges);
            return;
        }
        if self.selection_range().is_some() {
            self.record_undo(EditGroupKind::Discrete);
            let removed_at = self.remove_active_selection_internal();
            let dirty_line = self.rope.char_to_line(removed_at);
            self.cursor_char = removed_at;
            self.selection_anchor = None;
            self.preferred_col = None;
            self.last_edit_cursor = None;
            self.bump_revision_from(dirty_line);
            return;
        }
        let len = self.rope.len_chars();
        if self.cursor_char >= len {
            return;
        }
        let end = if word {
            self.next_word_boundary(self.cursor_char)
        } else {
            self.cursor_char + 1
        };
        let group = if word {
            EditGroupKind::Discrete
        } else {
            EditGroupKind::DeleteChar
        };
        self.record_undo(group);
        let dirty_line = self.rope.char_to_line(self.cursor_char);
        self.rope.remove(self.cursor_char..end);
        self.preferred_col = None;
        self.last_edit_cursor = if group == EditGroupKind::DeleteChar {
            Some(self.cursor_char)
        } else {
            None
        };
        self.bump_revision_from(dirty_line);
    }

    fn apply_multi_removals(&mut self, ranges: &[(usize, usize)]) {
        let mut sorted = ranges.to_vec();
        sorted.sort_by_key(|&(s, e)| (s, e));
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(sorted.len());
        for (start, end) in sorted {
            if let Some(last) = merged.last_mut()
                && start <= last.1
            {
                last.1 = last.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        let mut offset = 0isize;
        let mut earliest_dirty = self.rope.len_lines().saturating_sub(1);
        let mut next_cursors = Vec::with_capacity(merged.len());
        for (start, end) in merged {
            let adj_start = (start as isize + offset).max(0) as usize;
            let adj_end = (end as isize + offset).max(adj_start as isize) as usize;
            let max_len = self.rope.len_chars();
            let cs = adj_start.min(max_len);
            let ce = adj_end.min(max_len);
            earliest_dirty = earliest_dirty.min(self.rope.char_to_line(cs));
            if ce > cs {
                self.rope.remove(cs..ce);
                offset -= (ce - cs) as isize;
            }
            next_cursors.push(CursorSelection {
                cursor: cs,
                anchor: None,
            });
        }
        self.apply_cursors(next_cursors, None);
        self.preferred_col = None;
        self.last_edit_cursor = None;
        self.bump_revision_from(earliest_dirty);
    }

    pub fn indent(&mut self) {
        if let Some(range) = self.selection_range() {
            let start_line = self.rope.char_to_line(range.start_char);
            let mut end_line = self.rope.char_to_line(range.end_char);
            if end_line > start_line && range.end_char == self.rope.line_to_char(end_line) {
                end_line -= 1;
            }
            let full_single_line = start_line == end_line
                && range.start_char == self.rope.line_to_char(start_line)
                && range.end_char
                    >= self.rope.line_to_char(start_line) + self.line_text(start_line).chars().count()
                && range.end_char > range.start_char;
            if end_line > start_line || full_single_line {
                let indent_unit = self.indent_unit();
                self.record_undo(EditGroupKind::Discrete);
                let mut added_before_anchor = 0usize;
                let mut total_added = 0usize;
                let indent_len = indent_unit.chars().count();
                for line in (start_line..=end_line).rev() {
                    let line_start = self.rope.line_to_char(line);
                    self.rope.insert(line_start, indent_unit);
                    total_added += indent_len;
                    if line == start_line {
                        added_before_anchor = indent_len;
                    }
                }
                if let Some(anchor) = self.selection_anchor {
                    if anchor <= self.cursor_char {
                        self.selection_anchor = Some(anchor + added_before_anchor);
                        self.cursor_char += total_added;
                    } else {
                        self.cursor_char += added_before_anchor;
                        self.selection_anchor = Some(anchor + total_added);
                    }
                }
                self.preferred_col = None;
                self.bump_revision_from(start_line);
                return;
            }
        }
        let anchor_char = self
            .selection_range()
            .map_or(self.cursor_char, |r| r.start_char);
        let (line_idx, col) = self.char_to_line_col(anchor_char);
        let tab_w = self.tab_size.max(1);
        let visual_col = self.visual_col_on_line(line_idx, col);
        let spaces = tab_w - (visual_col % tab_w);
        let padding = " ".repeat(spaces);
        self.insert_text(&padding);
    }

    pub fn unindent(&mut self) {
        let (start_line, end_line) = if let Some(range) = self.selection_range() {
            let s_line = self.rope.char_to_line(range.start_char);
            let mut e_line = self.rope.char_to_line(range.end_char);
            if e_line > s_line && range.end_char == self.rope.line_to_char(e_line) {
                e_line -= 1;
            }
            (s_line, e_line)
        } else {
            let line = self.rope.char_to_line(self.cursor_char);
            (line, line)
        };

        let mut removals: Vec<(usize, usize)> = Vec::new();
        for line in start_line..=end_line {
            let text = self.line_text(line);
            let remove_count = if text.starts_with('\t') {
                1
            } else {
                text.chars()
                    .take(self.tab_size)
                    .take_while(|c| *c == ' ')
                    .count()
            };
            if remove_count > 0 {
                removals.push((self.rope.line_to_char(line), remove_count));
            }
        }
        if removals.is_empty() {
            return;
        }

        self.record_undo(EditGroupKind::Discrete);
        for &(line_start, count) in removals.iter().rev() {
            self.rope.remove(line_start..(line_start + count));
            if self.cursor_char > line_start {
                let shift = count.min(self.cursor_char - line_start);
                self.cursor_char -= shift;
            }
            if let Some(anchor) = self.selection_anchor
                && anchor > line_start
            {
                let shift = count.min(anchor - line_start);
                self.selection_anchor = Some(anchor - shift);
            }
        }
        self.preferred_col = None;
        self.bump_revision_from(start_line);
    }

    pub fn replace_range(&mut self, start_char: usize, end_char: usize, replacement: &str) {
        let len = self.rope.len_chars();
        let start = start_char.min(len);
        let end = end_char.min(len).max(start);
        let normalized = replacement.replace("\r\n", "\n");
        let dirty_line = self.rope.char_to_line(start);
        self.record_undo(EditGroupKind::Discrete);
        if end > start {
            self.rope.remove(start..end);
        }
        self.rope.insert(start, &normalized);
        self.cursor_char = start + normalized.chars().count();
        self.selection_anchor = None;
        self.preferred_col = None;
        self.bump_revision_from(dirty_line);
    }

    pub fn replace_all_text(&mut self, new_text: String, next_cursor: usize) {
        self.record_undo(EditGroupKind::Discrete);
        let normalized = new_text.replace("\r\n", "\n");
        let next_rope = Rope::from_str(&normalized);
        let dirty_line = first_differing_line(&self.rope, &next_rope);
        self.rope = next_rope;
        self.cursor_char = next_cursor.min(self.rope.len_chars());
        self.selection_anchor = None;
        self.extra_cursors.clear();
        self.preferred_col = None;
        self.bump_revision_from(dirty_line);
    }

    pub fn move_cursor(&mut self, movement: CursorMove, extend_selection: bool) {
        if !self.extra_cursors.is_empty() {
            let cursors = self.all_cursors();
            let mut moved = Vec::with_capacity(cursors.len());
            for c in cursors {
                moved.push(self.compute_moved_cursor(c, movement, extend_selection));
            }
            self.apply_cursors(moved, None);
            self.preferred_col = None;
            self.last_edit_cursor = None;
            return;
        }
        if !extend_selection
            && let Some(range) = self.selection_range()
            && matches!(
                movement,
                CursorMove::Left | CursorMove::Right | CursorMove::Up | CursorMove::Down
            )
        {
            self.selection_anchor = None;
            self.preferred_col = None;
            match movement {
                CursorMove::Left => {
                    self.cursor_char = range.start_char;
                    return;
                }
                CursorMove::Right => {
                    self.cursor_char = range.end_char;
                    return;
                }
                CursorMove::Up => {
                    self.cursor_char = range.start_char;
                    self.move_vertical(-1);
                    return;
                }
                CursorMove::Down => {
                    self.cursor_char = range.end_char;
                    self.move_vertical(1);
                    return;
                }
                _ => {}
            }
        }

        if extend_selection {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some(self.cursor_char);
            }
        } else {
            self.selection_anchor = None;
        }

        let len = self.rope.len_chars();
        match movement {
            CursorMove::Left => {
                self.cursor_char = self.cursor_char.saturating_sub(1);
                self.preferred_col = None;
            }
            CursorMove::Right => {
                self.cursor_char = (self.cursor_char + 1).min(len);
                self.preferred_col = None;
            }
            CursorMove::WordLeft => {
                self.cursor_char = self.previous_word_boundary(self.cursor_char);
                self.preferred_col = None;
            }
            CursorMove::WordRight => {
                self.cursor_char = self.next_word_boundary(self.cursor_char);
                self.preferred_col = None;
            }
            CursorMove::LineStart => {
                let (line, col) = self.cursor_line_col();
                let text = self.line_text(line);
                let indent_col = text
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .count();
                let target_col = if col != indent_col && indent_col < text.chars().count() {
                    indent_col
                } else {
                    0
                };
                self.cursor_char = self.line_col_to_char(line, target_col);
                self.preferred_col = None;
            }
            CursorMove::LineEnd => {
                let (line, _) = self.cursor_line_col();
                let line_len = self.line_visible_len(line);
                self.cursor_char = self.line_col_to_char(line, line_len);
                self.preferred_col = None;
            }
            CursorMove::DocumentStart => {
                self.cursor_char = 0;
                self.preferred_col = None;
            }
            CursorMove::DocumentEnd => {
                self.cursor_char = len;
                self.preferred_col = None;
            }
            CursorMove::Up => {
                self.move_vertical(-1);
            }
            CursorMove::Down => {
                self.move_vertical(1);
            }
            CursorMove::PageUp(lines) => {
                self.move_vertical(-(lines as isize));
            }
            CursorMove::PageDown(lines) => {
                self.move_vertical(lines as isize);
            }
        }
        self.last_edit_cursor = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn copy_selection_or_line(&mut self) -> String {
        if !self.extra_cursors.is_empty() {
            let cursors = self.all_cursors();
            let parts: Vec<String> = cursors
                .iter()
                .map(|c| {
                    if let Some(range) = c.range() {
                        self.rope.slice(range.start_char..range.end_char).to_string()
                    } else {
                        let (line_idx, _) = self.char_to_line_col(c.cursor);
                        self.line_text(line_idx)
                    }
                })
                .collect();
            return parts.join("\n");
        }
        let selected = self.selected_text();
        if !selected.is_empty() {
            selected
        } else {
            self.current_line_for_clipboard(false)
        }
    }

    pub fn cut_selection_or_line(&mut self) -> String {
        if !self.extra_cursors.is_empty() {
            let copied = self.copy_selection_or_line();
            let any_selection = self.all_cursors().iter().any(|c| c.range().is_some());
            if any_selection {
                let ranges: Vec<(usize, usize)> = self
                    .all_cursors()
                    .into_iter()
                    .filter_map(|c| c.range().map(|r| (r.start_char, r.end_char)))
                    .collect();
                if !ranges.is_empty() {
                    self.record_undo(EditGroupKind::Discrete);
                    self.apply_multi_removals(&ranges);
                }
            }
            return copied;
        }
        let selected = self.selected_text();
        if !selected.is_empty() {
            self.backspace(false);
            selected
        } else {
            self.current_line_for_clipboard(true)
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        let dirty_line = first_differing_line(&self.rope, &prev.rope);
        let current = UndoEntry {
            rope: self.rope.clone(),
            cursor_char: self.cursor_char,
            selection_anchor: self.selection_anchor,
            extra_cursors: self.extra_cursors.clone(),
            recorded_at: Instant::now(),
            group: EditGroupKind::Discrete,
            state_id: self.state_id,
        };
        Self::push_bounded(&mut self.redo_stack, current);
        self.rope = prev.rope;
        let max_len = self.rope.len_chars();
        self.cursor_char = prev.cursor_char.min(max_len);
        self.selection_anchor = prev.selection_anchor.map(|idx| idx.min(max_len));
        self.extra_cursors = prev.extra_cursors;
        normalize_cursors(&mut self.extra_cursors, max_len);
        self.preferred_col = None;
        self.state_id = prev.state_id;
        self.last_edit_cursor = None;
        self.bump_revision_from(dirty_line);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop_back() else {
            return false;
        };
        let dirty_line = first_differing_line(&self.rope, &next.rope);
        let current = UndoEntry {
            rope: self.rope.clone(),
            cursor_char: self.cursor_char,
            selection_anchor: self.selection_anchor,
            extra_cursors: self.extra_cursors.clone(),
            recorded_at: Instant::now(),
            group: EditGroupKind::Discrete,
            state_id: self.state_id,
        };
        Self::push_bounded(&mut self.undo_stack, current);
        self.rope = next.rope;
        let max_len = self.rope.len_chars();
        self.cursor_char = next.cursor_char.min(max_len);
        self.selection_anchor = next.selection_anchor.map(|idx| idx.min(max_len));
        self.extra_cursors = next.extra_cursors;
        normalize_cursors(&mut self.extra_cursors, max_len);
        self.preferred_col = None;
        self.state_id = next.state_id;
        self.last_edit_cursor = None;
        self.bump_revision_from(dirty_line);
        true
    }

    pub fn matching_brackets(&self) -> Option<(usize, usize)> {
        let len = self.rope.len_chars();
        if len == 0 {
            return None;
        }
        let candidates = [
            Some(self.cursor_char).filter(|&i| i < len),
            self.cursor_char.checked_sub(1),
        ];
        for candidate in candidates.into_iter().flatten() {
            let ch = self.rope.char(candidate);
            if let Some((partner, forward)) = bracket_partner(ch)
                && let Some(matched) = self.scan_matching_bracket(candidate, ch, partner, forward)
            {
                return Some((candidate, matched));
            }
        }
        None
    }

    fn scan_matching_bracket(
        &self,
        origin: usize,
        open_ch: char,
        target_ch: char,
        forward: bool,
    ) -> Option<usize> {
        let len = self.rope.len_chars();
        let mut depth = 0usize;
        if forward {
            let limit = (origin + MAX_BRACKET_SCAN).min(len);
            for idx in origin..limit {
                let c = self.rope.char(idx);
                if c == open_ch {
                    depth += 1;
                } else if c == target_ch {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(idx);
                    }
                }
            }
        } else {
            let start_bound = origin.saturating_sub(MAX_BRACKET_SCAN);
            for idx in (start_bound..=origin).rev() {
                let c = self.rope.char(idx);
                if c == open_ch {
                    depth += 1;
                } else if c == target_ch {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(idx);
                    }
                }
            }
        }
        None
    }

    fn compute_moved_cursor(
        &self,
        mut state: CursorSelection,
        movement: CursorMove,
        extend_selection: bool,
    ) -> CursorSelection {
        if !extend_selection
            && let Some(range) = state.range()
            && matches!(
                movement,
                CursorMove::Left | CursorMove::Right | CursorMove::Up | CursorMove::Down
            )
        {
            state.anchor = None;
            state.cursor = match movement {
                CursorMove::Left => range.start_char,
                CursorMove::Right => range.end_char,
                CursorMove::Up => self.vertical_target(range.start_char, -1),
                CursorMove::Down => self.vertical_target(range.end_char, 1),
                _ => state.cursor,
            };
            return state;
        }
        if extend_selection {
            if state.anchor.is_none() {
                state.anchor = Some(state.cursor);
            }
        } else {
            state.anchor = None;
        }
        let len = self.rope.len_chars();
        state.cursor = match movement {
            CursorMove::Left => state.cursor.saturating_sub(1),
            CursorMove::Right => (state.cursor + 1).min(len),
            CursorMove::WordLeft => self.previous_word_boundary(state.cursor),
            CursorMove::WordRight => self.next_word_boundary(state.cursor),
            CursorMove::LineStart => {
                let (line, col) = self.char_to_line_col(state.cursor);
                let text = self.line_text(line);
                let indent_col = text
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .count();
                let target_col = if col != indent_col && indent_col < text.chars().count() {
                    indent_col
                } else {
                    0
                };
                self.line_col_to_char(line, target_col)
            }
            CursorMove::LineEnd => {
                let (line, _) = self.char_to_line_col(state.cursor);
                let line_len = self.line_visible_len(line);
                self.line_col_to_char(line, line_len)
            }
            CursorMove::DocumentStart => 0,
            CursorMove::DocumentEnd => len,
            CursorMove::Up => self.vertical_target(state.cursor, -1),
            CursorMove::Down => self.vertical_target(state.cursor, 1),
            CursorMove::PageUp(lines) => self.vertical_target(state.cursor, -(lines as isize)),
            CursorMove::PageDown(lines) => self.vertical_target(state.cursor, lines as isize),
        };
        state
    }

    fn vertical_target(&self, from_char: usize, delta: isize) -> usize {
        let (line, col) = self.char_to_line_col(from_char);
        let max_line = self.line_count().saturating_sub(1);
        let target_line = (line as isize + delta).clamp(0, max_line as isize) as usize;
        self.line_col_to_char(target_line, col)
    }

    fn move_vertical(&mut self, delta: isize) {
        let (line, col) = self.cursor_line_col();
        let desired_col = self.preferred_col.unwrap_or(col);
        let max_line = self.line_count().saturating_sub(1);
        let target_line = (line as isize + delta).clamp(0, max_line as isize) as usize;
        self.cursor_char = self.line_col_to_char(target_line, desired_col);
        self.preferred_col = Some(desired_col);
    }

    fn remove_active_selection_internal(&mut self) -> usize {
        if let Some(range) = self.selection_range() {
            self.rope.remove(range.start_char..range.end_char);
            range.start_char
        } else {
            self.cursor_char
        }
    }

    fn previous_word_boundary(&self, from: usize) -> usize {
        let mut idx = from.min(self.rope.len_chars());
        if idx == 0 {
            return 0;
        }
        let prev = self.rope.char(idx - 1);
        if prev == '\n' {
            idx -= 1;
            if idx > 0 && self.rope.char(idx - 1) == '\r' {
                idx -= 1;
            }
            return idx;
        }
        if prev == '\r' {
            return idx - 1;
        }
        while idx > 0 {
            let ch = self.rope.char(idx - 1);
            if ch == '\n' || ch == '\r' || !ch.is_whitespace() {
                break;
            }
            idx -= 1;
        }
        if idx == 0 {
            return 0;
        }
        let ch = self.rope.char(idx - 1);
        if ch == '\n' || ch == '\r' {
            return idx;
        }
        let word = is_word_char(ch);
        while idx > 0 {
            let c = self.rope.char(idx - 1);
            if c.is_whitespace() || is_word_char(c) != word {
                break;
            }
            idx -= 1;
        }
        idx
    }

    fn next_word_boundary(&self, from: usize) -> usize {
        let len = self.rope.len_chars();
        let mut idx = from.min(len);
        if idx >= len {
            return len;
        }
        let first = self.rope.char(idx);
        if first == '\r' {
            idx += 1;
            if idx < len && self.rope.char(idx) == '\n' {
                idx += 1;
            }
            return idx;
        }
        if first == '\n' {
            return idx + 1;
        }
        while idx < len {
            let ch = self.rope.char(idx);
            if ch == '\n' || ch == '\r' || !ch.is_whitespace() {
                break;
            }
            idx += 1;
        }
        if idx >= len {
            return len;
        }
        let ch = self.rope.char(idx);
        if ch == '\n' || ch == '\r' {
            return idx;
        }
        let word = is_word_char(ch);
        while idx < len {
            let c = self.rope.char(idx);
            if c.is_whitespace() || is_word_char(c) != word {
                break;
            }
            idx += 1;
        }
        idx
    }

    fn record_undo(&mut self, group: EditGroupKind) {
        self.redo_stack.clear();
        let now = Instant::now();
        let contiguous =
            group != EditGroupKind::Discrete && self.last_edit_cursor == Some(self.cursor_char);
        let can_coalesce = contiguous
            && self.state_id != self.clean_state_id
            && self.undo_stack.back().is_some_and(|last| {
                last.group == group
                    && now.duration_since(last.recorded_at).as_millis() <= UNDO_COALESCE_MS
            });
        if group == EditGroupKind::Discrete {
            self.last_edit_cursor = None;
        }
        if !can_coalesce {
            Self::push_bounded(
                &mut self.undo_stack,
                UndoEntry {
                    rope: self.rope.clone(),
                    cursor_char: self.cursor_char,
                    selection_anchor: self.selection_anchor,
                    extra_cursors: self.extra_cursors.clone(),
                    recorded_at: now,
                    group,
                    state_id: self.state_id,
                },
            );
        }
        self.state_id = self.next_state_id;
        self.next_state_id += 1;
    }

    fn bump_revision_from(&mut self, dirty_line: usize) {
        self.revision += 1;
        if self.edit_history.len() >= EDIT_HISTORY_LIMIT {
            self.edit_history.pop_front();
        }
        self.edit_history.push_back((self.revision, dirty_line));
    }

    fn push_bounded(stack: &mut VecDeque<UndoEntry>, entry: UndoEntry) {
        if stack.len() >= UNDO_HISTORY_LIMIT {
            stack.pop_front();
        }
        stack.push_back(entry);
    }

    fn target_line_span(&self) -> (usize, usize) {
        if let Some(range) = self.selection_range() {
            let start_line = self.rope.char_to_line(range.start_char);
            let mut end_line = self.rope.char_to_line(range.end_char);
            if end_line > start_line && range.end_char == self.rope.line_to_char(end_line) {
                end_line -= 1;
            }
            (start_line, end_line)
        } else {
            let line = self.rope.char_to_line(self.cursor_char);
            (line, line)
        }
    }
}

fn normalize_cursors(cursors: &mut Vec<CursorSelection>, max_len: usize) {
    for c in cursors.iter_mut() {
        c.cursor = c.cursor.min(max_len);
        c.anchor = c.anchor.map(|a| a.min(max_len));
        if c.anchor == Some(c.cursor) {
            c.anchor = None;
        }
    }
    cursors.sort_by_key(|c| {
        let (s, e) = c.bounds();
        (s, e, c.cursor)
    });
    let mut merged: Vec<CursorSelection> = Vec::with_capacity(cursors.len());
    for next in cursors.drain(..) {
        let (ns, ne) = next.bounds();
        if let Some(prev) = merged.last_mut() {
            let (ps, pe) = prev.bounds();
            let overlaps = if ps == pe && ns == ne {
                ps == ns
            } else {
                ns < pe || (ns == pe && (ps == pe || ns == ne))
            };
            if overlaps {
                let merged_start = ps.min(ns);
                let merged_end = pe.max(ne);
                if merged_start == merged_end {
                    prev.cursor = merged_start;
                    prev.anchor = None;
                } else if next.anchor.is_some_and(|a| a > next.cursor) {
                    prev.anchor = Some(merged_end);
                    prev.cursor = merged_start;
                } else {
                    prev.anchor = Some(merged_start);
                    prev.cursor = merged_end;
                }
                continue;
            }
        }
        merged.push(next);
    }
    *cursors = merged;
}

fn char_to_byte_idx(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(text.len())
}

fn ranges_overlap(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

fn find_next_non_overlapping_match(
    text: &str,
    query: &str,
    query_chars: usize,
    search_start_byte: usize,
    existing: &[(usize, usize)],
) -> Option<(usize, usize)> {
    let ranges_to_try = [search_start_byte..text.len(), 0..search_start_byte];
    for slice_range in ranges_to_try {
        let mut cursor = slice_range.start;
        while cursor < slice_range.end {
            let haystack = &text[cursor..];
            let Some(rel_byte) = haystack.find(query) else {
                break;
            };
            let abs_byte = cursor + rel_byte;
            if abs_byte >= slice_range.end && slice_range.start == 0 {
                break;
            }
            let start_char = text[..abs_byte].chars().count();
            let end_char = start_char + query_chars;
            if !existing.iter().any(|&ex| ranges_overlap(ex, (start_char, end_char))) {
                return Some((start_char, end_char));
            }
            cursor = abs_byte + query.len().max(1);
        }
    }
    None
}

fn rope_slice_visual_cols(slice: &ropey::RopeSlice<'_>, max_chars: usize) -> usize {
    let mut col = 0usize;
    for (idx, ch) in slice.chars().enumerate() {
        if idx >= max_chars || ch == '\n' || ch == '\r' {
            break;
        }
        if ch == '\t' {
            col += TAB_SIZE;
        } else {
            col += 1;
        }
    }
    col
}

fn first_differing_line(prev: &Rope, next: &Rope) -> usize {
    let shared = prev.len_lines().min(next.len_lines());
    for line in 0..shared {
        if prev.line(line) != next.line(line) {
            return line;
        }
    }
    shared
}

fn adjust_pos_after_remove(pos: usize, start: usize, end: usize) -> usize {
    if pos <= start {
        pos
    } else if pos >= end {
        pos - (end - start)
    } else {
        start
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn bracket_partner(ch: char) -> Option<(char, bool)> {
    match ch {
        '(' => Some((')', true)),
        '[' => Some((']', true)),
        '{' => Some(('}', true)),
        ')' => Some(('(', false)),
        ']' => Some(('[', false)),
        '}' => Some(('{', false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_deletes_and_undoes_text() {
        let mut buf = EditorBuffer::from_raw_text("const a = 1;\nconst b = 2;");
        buf.set_cursor(6, false);
        buf.select_word_at(6);
        assert_eq!(buf.selected_text(), "a");

        buf.insert_text("alpha");
        assert_eq!(buf.line_text(0), "const alpha = 1;");
        assert!(buf.is_dirty());

        assert!(buf.undo());
        assert_eq!(buf.line_text(0), "const a = 1;");
        assert!(!buf.is_dirty());
        assert!(buf.redo());
        assert_eq!(buf.line_text(0), "const alpha = 1;");
        assert!(buf.is_dirty());
    }

    #[test]
    fn undo_to_saved_state_clears_dirty_even_during_fast_edits() {
        let mut buf = EditorBuffer::from_raw_text("ab");
        buf.set_cursor(2, false);
        buf.insert_text("c");
        assert!(buf.is_dirty());
        buf.mark_saved();
        assert!(!buf.is_dirty());

        buf.insert_text("d");
        buf.insert_text("e");
        assert!(buf.is_dirty());

        assert!(buf.undo());
        assert_eq!(buf.text_string(), "abc");
        assert!(!buf.is_dirty());

        assert!(buf.undo());
        assert_eq!(buf.text_string(), "ab");
        assert!(buf.is_dirty());

        assert!(buf.redo());
        assert_eq!(buf.text_string(), "abc");
        assert!(!buf.is_dirty());
    }

    #[test]
    fn preserves_crlf_on_export_and_matches_brackets() {
        let mut buf = EditorBuffer::from_raw_text("function f() {\r\n  return [1];\r\n}");
        buf.set_cursor(13, false);
        let pair = buf.matching_brackets();
        assert_eq!(pair, Some((13, 29)));
        assert_eq!(
            buf.export_for_save(),
            "function f() {\r\n  return [1];\r\n}"
        );
    }

    #[test]
    fn indent_on_single_full_line_selection_indents_instead_of_erasing() {
        let mut buf = EditorBuffer::from_raw_text("const x = 1;\nconst y = 2;");
        buf.select_line(0);
        buf.indent();
        assert_eq!(buf.line_text(0), "  const x = 1;");
        assert_eq!(buf.line_text(1), "const y = 2;");
        buf.unindent();
        assert_eq!(buf.line_text(0), "const x = 1;");
    }

    #[test]
    fn insert_newline_split_pair_formats_block() {
        let mut buf = EditorBuffer::from_raw_text("function cos() {}");
        buf.set_cursor(16, false);
        buf.insert_newline_split_pair();
        assert_eq!(buf.text_string(), "function cos() {\n  \n}");
        assert_eq!(buf.cursor_line_col(), (1, 2));
    }

    #[test]
    fn toggle_line_comment_and_move_lines_preserve_content() {
        let mut buf = EditorBuffer::from_raw_text("let a = 1;\nlet b = 2;");
        buf.set_cursor(0, false);
        buf.toggle_line_comment("//", "");
        assert_eq!(buf.line_text(0), "// let a = 1;");
        buf.toggle_line_comment("//", "");
        assert_eq!(buf.line_text(0), "let a = 1;");
        buf.move_lines(true);
        assert_eq!(buf.line_text(0), "let b = 2;");
        assert_eq!(buf.line_text(1), "let a = 1;");
    }

    #[test]
    fn select_word_and_line_range_handle_edges_and_directions() {
        let mut buf = EditorBuffer::from_raw_text("const  alpha = beta;\nsecond");
        buf.select_word_at(8);
        assert_eq!(buf.selected_text(), "alpha");

        buf.select_word_at(5);
        assert_eq!(buf.selected_text(), "  ");

        buf.select_word_at(20);
        assert!(buf.selection_range().is_none());
        assert_eq!(buf.cursor_char(), 20);

        buf.set_cursor(12, false);
        buf.select_word_near_cursor();
        assert_eq!(buf.selected_text(), "alpha");

        buf.select_line_range(1, 0);
        assert_eq!(buf.selected_text(), "const  alpha = beta;\nsecond");
        assert_eq!(buf.cursor_char(), 0);
    }

    #[test]
    fn move_lines_preserves_single_trailing_newline() {
        let mut buf = EditorBuffer::from_raw_text("first\nsecond\n");
        buf.set_cursor(2, false);
        buf.move_lines(true);
        assert_eq!(buf.text_string(), "second\nfirst\n");
        assert_eq!(buf.cursor_char(), 9);

        buf.move_lines(true);
        assert_eq!(buf.text_string(), "second\nfirst\n");
    }

    #[test]
    fn toggle_comment_tracks_col_zero_cursor_and_preserves_trailing_spaces() {
        let mut buf = EditorBuffer::from_raw_text("let a = 1;  ");
        buf.set_cursor(0, false);
        buf.toggle_line_comment("//", "");
        assert_eq!(buf.text_string(), "// let a = 1;  ");
        assert_eq!(buf.cursor_char(), 3);

        buf.toggle_line_comment("//", "");
        assert_eq!(buf.text_string(), "let a = 1;  ");
        assert_eq!(buf.cursor_char(), 0);
    }

    #[test]
    fn undo_does_not_coalesce_across_cursor_jumps() {
        let mut buf = EditorBuffer::from_raw_text("alpha beta");
        buf.set_cursor(5, false);
        buf.insert_text("1");
        buf.set_cursor(0, false);
        buf.insert_text("2");
        assert_eq!(buf.text_string(), "2alpha1 beta");

        assert!(buf.undo());
        assert_eq!(buf.text_string(), "alpha1 beta");
        assert!(buf.undo());
        assert_eq!(buf.text_string(), "alpha beta");
    }

    #[test]
    fn tracks_dirty_lines_and_max_visual_cols_across_edits_and_undo() {
        let mut buf = EditorBuffer::from_raw_text("a\n\tbb\nccc");
        assert_eq!(buf.max_visual_cols(), 4);
        assert_eq!(buf.earliest_dirty_line_since(0), None);

        let rev0 = buf.revision();
        buf.set_cursor(buf.line_col_to_char(2, 3), false);
        buf.insert_text("dddd");
        assert_eq!(buf.max_visual_cols(), 7);
        let rev1 = buf.revision();
        assert_eq!(buf.earliest_dirty_line_since(rev0), Some(2));
        assert_eq!(buf.earliest_dirty_line_since(rev1), None);

        assert!(buf.undo());
        assert_eq!(buf.max_visual_cols(), 4);
        assert_eq!(buf.earliest_dirty_line_since(rev1), Some(2));
        assert_eq!(buf.earliest_dirty_line_since(rev0), Some(2));

        let mut scratch = String::new();
        buf.append_line_text_to(1, &mut scratch);
        assert_eq!(scratch, "\tbb");
        assert_eq!(buf.line_visual_col(1, 2), 3);
    }

    #[test]
    fn copy_cut_line_and_undo_redo_state_helpers_behave_correctly() {
        let mut buf = EditorBuffer::from_raw_text("alpha\nbeta\ngamma");
        assert!(!buf.can_undo());
        assert!(!buf.can_redo());

        buf.set_cursor(buf.line_col_to_char(1, 2), false);
        assert_eq!(buf.copy_selection_or_line(), "beta\n");

        let cut = buf.cut_selection_or_line();
        assert_eq!(cut, "beta\n");
        assert_eq!(buf.text_string(), "alpha\ngamma");
        assert!(buf.can_undo());

        assert!(buf.undo());
        assert_eq!(buf.text_string(), "alpha\nbeta\ngamma");
        assert!(buf.can_redo());

        let start = buf.line_col_to_char(0, 1);
        let end = buf.line_col_to_char(0, 4);
        buf.set_cursor(start, false);
        buf.set_cursor(end, true);
        assert_eq!(buf.copy_selection_or_line(), "lph");
        assert_eq!(buf.cut_selection_or_line(), "lph");
        assert_eq!(buf.text_string(), "aa\nbeta\ngamma");
    }

    #[test]
    fn multi_cursor_add_edit_merge_paste_clear_and_undo() {
        let mut buf = EditorBuffer::from_raw_text("foo = 1;\nbar = foo;\nfoo();");
        buf.set_cursor(1, false);
        assert!(buf.add_next_occurrence());
        assert_eq!(buf.selected_text(), "foo");
        assert_eq!(buf.cursor_count(), 1);

        assert!(buf.add_next_occurrence());
        assert_eq!(buf.cursor_count(), 2);
        assert!(buf.has_extra_cursors());
        assert_eq!(buf.total_selected_chars(), 6);

        assert!(buf.add_next_occurrence());
        assert_eq!(buf.cursor_count(), 3);

        buf.insert_text("baz");
        assert_eq!(buf.text_string(), "baz = 1;\nbar = baz;\nbaz();");

        buf.backspace(false);
        assert_eq!(buf.text_string(), "ba = 1;\nbar = ba;\nba();");

        buf.insert_text("z");
        assert_eq!(buf.text_string(), "baz = 1;\nbar = baz;\nbaz();");

        buf.paste_text("x\ny\nz");
        assert_eq!(buf.text_string(), "bazx = 1;\nbar = bazy;\nbazz();");

        assert!(buf.clear_extra_cursors());
        assert!(!buf.has_extra_cursors());
        assert_eq!(buf.cursor_count(), 1);

        assert!(buf.undo());
        assert_eq!(buf.text_string(), "baz = 1;\nbar = baz;\nbaz();");
        assert!(buf.redo());
        assert_eq!(buf.text_string(), "bazx = 1;\nbar = bazy;\nbazz();");
    }

    #[test]
    fn multi_cursor_delete_merges_overlapping_carets() {
        let mut buf = EditorBuffer::from_raw_text("a a");
        buf.set_cursor(0, false);
        assert!(buf.add_next_occurrence());
        assert!(buf.add_next_occurrence());
        assert_eq!(buf.cursor_count(), 2);
        buf.set_cursor(0, false);
        assert!(buf.add_next_occurrence());
        buf.delete_forward(false);
        assert_eq!(buf.text_string(), " a");
    }

    #[test]
    fn duplicate_lines_handles_up_down_and_trailing_newline() {
        let mut buf = EditorBuffer::from_raw_text("one\ntwo\nthree");
        buf.set_cursor(buf.line_col_to_char(1, 1), false);
        buf.duplicate_lines(true);
        assert_eq!(buf.text_string(), "one\ntwo\ntwo\nthree");

        buf.duplicate_lines(false);
        assert_eq!(buf.text_string(), "one\ntwo\ntwo\ntwo\nthree");

        let mut trailing = EditorBuffer::from_raw_text("alpha\nbeta\n");
        trailing.set_cursor(trailing.line_col_to_char(1, 0), false);
        trailing.duplicate_lines(true);
        assert_eq!(trailing.text_string(), "alpha\nbeta\nbeta\n");
    }

    #[test]
    fn goto_line_col_clamps_bounds_and_toggle_line_ending_updates_export() {
        let mut buf = EditorBuffer::from_raw_text("first\nsecond");
        buf.goto_line_col(999, 999);
        assert_eq!(buf.cursor_line_col(), (1, 6));

        buf.goto_line_col(0, 0);
        assert_eq!(buf.cursor_line_col(), (0, 0));

        assert_eq!(buf.line_ending(), LineEnding::Lf);
        buf.toggle_line_ending();
        assert_eq!(buf.line_ending(), LineEnding::CrLf);
        assert_eq!(buf.export_for_save(), "first\r\nsecond");
        buf.toggle_line_ending();
        assert_eq!(buf.line_ending(), LineEnding::Lf);
        assert_eq!(buf.export_for_save(), "first\nsecond");
    }

    #[test]
    fn word_boundaries_stop_at_line_breaks_before_crossing() {
        let mut buf = EditorBuffer::from_raw_text("pub fn main() {\n  println!(\"hi\");\n}");
        let before_println = buf.line_col_to_char(1, 2);
        buf.set_cursor(before_println, false);

        buf.move_cursor(CursorMove::WordLeft, true);
        assert_eq!(buf.selected_text(), "  ");
        assert_eq!(buf.cursor_line_col(), (1, 0));

        buf.move_cursor(CursorMove::WordLeft, true);
        assert_eq!(buf.selected_text(), "\n  ");
        assert_eq!(buf.cursor_line_col(), (0, 15));

        buf.move_cursor(CursorMove::WordRight, false);
        assert_eq!(buf.cursor_line_col(), (1, 0));
        buf.move_cursor(CursorMove::WordRight, false);
        assert_eq!(buf.cursor_line_col(), (1, 9));

        let mut crlf = EditorBuffer::from_raw_text("a {\r\n  b\r\n}");
        let before_b = crlf.line_col_to_char(1, 2);
        crlf.set_cursor(before_b, false);
        crlf.move_cursor(CursorMove::WordLeft, true);
        assert_eq!(crlf.selected_text(), "  ");
        crlf.move_cursor(CursorMove::WordLeft, false);
        assert_eq!(crlf.cursor_line_col(), (0, 3));
    }

    #[test]
    fn indent_and_unindent_follow_tab_size_stops() {
        let mut buf = EditorBuffer::from_raw_text("ab\ncd");
        buf.set_tab_size(4);
        buf.set_cursor(2, false);
        buf.indent();
        assert_eq!(buf.line_text(0), "ab  ");

        buf.set_cursor(4, false);
        buf.indent();
        assert_eq!(buf.line_text(0), "ab      ");

        buf.select_line(0);
        buf.indent();
        assert_eq!(buf.line_text(0), "    ab      ");
        buf.unindent();
        assert_eq!(buf.line_text(0), "ab      ");

        buf.set_cursor(0, false);
        buf.set_tab_size(2);
        buf.indent();
        assert_eq!(buf.line_text(0), "  ab      ");
    }

    #[test]
    fn newline_indent_and_split_pair_follow_tab_size() {
        let mut buf = EditorBuffer::from_raw_text("fn main() {}");
        buf.set_tab_size(4);
        buf.set_cursor(11, false);
        buf.insert_newline_split_pair();
        assert_eq!(buf.text_string(), "fn main() {\n    \n}");
        assert_eq!(buf.cursor_line_col(), (1, 4));

        let mut buf2 = EditorBuffer::from_raw_text("fn main() {");
        buf2.set_tab_size(4);
        buf2.set_cursor(11, false);
        buf2.insert_newline_with_indent();
        assert_eq!(buf2.text_string(), "fn main() {\n    ");
        assert_eq!(buf2.cursor_line_col(), (1, 4));
    }

    #[test]
    fn backspace_with_tab_stops_deletes_full_stop_at_boundary_and_one_in_middle() {
        let mut buf = EditorBuffer::from_raw_text("        x\n    \n  a ");
        buf.set_tab_size(4);

        buf.set_cursor(8, false);
        buf.backspace_with_tab_stops(false);
        assert_eq!(buf.line_text(0), "    x");
        assert_eq!(buf.cursor_line_col(), (0, 4));

        let line1_mid = buf.line_col_to_char(1, 2);
        buf.set_cursor(line1_mid, false);
        buf.backspace_with_tab_stops(false);
        assert_eq!(buf.line_text(1), "   ");
        assert_eq!(buf.cursor_line_col(), (1, 1));

        let line2_end = buf.line_col_to_char(2, 4);
        buf.set_cursor(line2_end, false);
        buf.backspace_with_tab_stops(false);
        assert_eq!(buf.line_text(2), "  a");

        let mut two = EditorBuffer::from_raw_text("    \n  ");
        two.set_tab_size(2);
        two.set_cursor(4, false);
        two.backspace_with_tab_stops(false);
        assert_eq!(two.line_text(0), "  ");
        two.set_cursor(1, false);
        two.backspace_with_tab_stops(false);
        assert_eq!(two.line_text(0), " ");

        let mut multi = EditorBuffer::from_raw_text("    a\n    b");
        multi.set_tab_size(4);
        let second_end = multi.line_col_to_char(1, 4);
        multi.apply_cursors(
            vec![
                CursorSelection {
                    cursor: 4,
                    anchor: None,
                },
                CursorSelection {
                    cursor: second_end,
                    anchor: None,
                },
            ],
            None,
        );
        multi.backspace_with_tab_stops(false);
        assert_eq!(multi.text_string(), "a\nb");
    }
}
