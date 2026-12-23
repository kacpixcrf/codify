use crate::constants::editor::{TAB_SIZE, indent_unit_for_tab_size, normalize_tab_size};
use crate::editor::agent_typing::segments::TextZone;
use crate::editor::buffer::CursorMove;
use crate::editor::pairs::{
    auto_close_tag_for_prefix, should_auto_close_pair, should_skip_closing,
    should_split_pair_on_enter,
};
use crate::models::editor::LanguageId;

#[derive(Debug, Clone)]
pub struct VirtualEditor {
    lines: Vec<Vec<char>>,
    pub line: usize,
    pub col: usize,
    tab_size: usize,
}

impl VirtualEditor {
    pub fn from_line_context(line_prefix: &str, line_suffix: &str) -> Self {
        Self::from_line_context_with_tab_size(line_prefix, line_suffix, TAB_SIZE)
    }

    pub fn from_line_context_with_tab_size(
        line_prefix: &str,
        line_suffix: &str,
        tab_size: usize,
    ) -> Self {
        let prefix_chars: Vec<char> = line_prefix.chars().collect();
        let suffix_chars: Vec<char> = line_suffix.chars().collect();
        let col = prefix_chars.len();
        let mut line = prefix_chars;
        line.extend(suffix_chars);
        Self {
            lines: vec![line],
            line: 0,
            col,
            tab_size: normalize_tab_size(tab_size),
        }
    }

    pub fn tab_size(&self) -> usize {
        self.tab_size
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line_len(&self, line_idx: usize) -> usize {
        self.lines.get(line_idx).map_or(0, Vec::len)
    }

    pub fn prev_char(&self) -> Option<char> {
        if self.col == 0 {
            if self.line == 0 {
                None
            } else {
                Some('\n')
            }
        } else {
            self.lines
                .get(self.line)
                .and_then(|l| l.get(self.col - 1).copied())
        }
    }

    pub fn next_char(&self) -> Option<char> {
        let current = self.lines.get(self.line)?;
        if self.col < current.len() {
            current.get(self.col).copied()
        } else if self.line + 1 < self.lines.len() {
            Some('\n')
        } else {
            None
        }
    }

    pub fn current_line_prefix(&self) -> String {
        self.lines
            .get(self.line)
            .map(|l| l[..self.col.min(l.len())].iter().collect())
            .unwrap_or_default()
    }

    pub fn current_line_suffix(&self) -> String {
        self.lines
            .get(self.line)
            .map(|l| l[self.col.min(l.len())..].iter().collect())
            .unwrap_or_default()
    }

    pub fn leading_whitespace(&self, line_idx: usize) -> String {
        self.lines
            .get(line_idx)
            .map(|l| {
                l.iter()
                    .copied()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn line_text(&self, line_idx: usize) -> String {
        self.lines
            .get(line_idx)
            .map(|l| l.iter().collect())
            .unwrap_or_default()
    }

    pub fn insert_char(&mut self, ch: char) {
        if ch == '\n' {
            let tail = self.lines[self.line].split_off(self.col);
            self.lines.insert(self.line + 1, tail);
            self.line += 1;
            self.col = 0;
            return;
        }
        if let Some(line) = self.lines.get_mut(self.line) {
            let at = self.col.min(line.len());
            line.insert(at, ch);
            self.col = at + 1;
        }
    }

    pub fn insert_str(&mut self, text: &str) {
        for ch in text.chars() {
            self.insert_char(ch);
        }
    }

    pub fn insert_pair(&mut self, open: char, close: char) {
        self.insert_char(open);
        if let Some(line) = self.lines.get_mut(self.line) {
            let at = self.col.min(line.len());
            line.insert(at, close);
        }
    }

    pub fn skip_closing(&mut self, expected: char) -> bool {
        if self.next_char() == Some(expected) {
            self.move_cursor(CursorMove::Right);
            true
        } else {
            false
        }
    }

    pub fn insert_newline_with_indent(&mut self) -> String {
        let leading = self.leading_whitespace(self.line);
        let prefix = self.current_line_prefix();
        let trimmed = prefix.trim_end();
        let extra = if trimmed.ends_with('{') || trimmed.ends_with('[') || trimmed.ends_with('(') {
            indent_unit_for_tab_size(self.tab_size)
        } else {
            ""
        };
        let auto_indent = format!("{leading}{extra}");
        let tail = self.lines[self.line].split_off(self.col);
        let mut next_line: Vec<char> = auto_indent.chars().collect();
        let next_col = next_line.len();
        next_line.extend(tail);
        self.lines.insert(self.line + 1, next_line);
        self.line += 1;
        self.col = next_col;
        auto_indent
    }

    pub fn insert_newline_split_pair(&mut self) -> (String, String) {
        let leading = self.leading_whitespace(self.line);
        let middle_indent = format!("{leading}{}", indent_unit_for_tab_size(self.tab_size));
        let tail = self.lines[self.line].split_off(self.col);
        let middle_line: Vec<char> = middle_indent.chars().collect();
        let middle_col = middle_line.len();
        let mut closing_line: Vec<char> = leading.chars().collect();
        closing_line.extend(tail);
        self.lines.insert(self.line + 1, middle_line);
        self.lines.insert(self.line + 2, closing_line);
        self.line += 1;
        self.col = middle_col;
        (middle_indent, leading)
    }

    pub fn backspace(&mut self, word: bool) {
        if self.col == 0 {
            if self.line == 0 {
                return;
            }
            let current = self.lines.remove(self.line);
            self.line -= 1;
            let prev_len = self.lines[self.line].len();
            self.lines[self.line].extend(current);
            self.col = prev_len;
            return;
        }
        if !word {
            let tab_w = self.tab_size.max(1);
            let remove_count = if self.col.is_multiple_of(tab_w)
                && self.lines[self.line][..self.col]
                    .iter()
                    .all(|ch| *ch == ' ')
            {
                tab_w
            } else {
                1
            };
            let target_col = self.col - remove_count;
            self.lines[self.line].drain(target_col..self.col);
            self.col = target_col;
            return;
        }
        let target_col = prev_word_col(&self.lines[self.line], self.col);
        self.lines[self.line].drain(target_col..self.col);
        self.col = target_col;
    }

    pub fn move_cursor(&mut self, movement: CursorMove) {
        match movement {
            CursorMove::Left => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.line > 0 {
                    self.line -= 1;
                    self.col = self.lines[self.line].len();
                }
            }
            CursorMove::Right => {
                let len = self.lines[self.line].len();
                if self.col < len {
                    self.col += 1;
                } else if self.line + 1 < self.lines.len() {
                    self.line += 1;
                    self.col = 0;
                }
            }
            CursorMove::Up => {
                if self.line > 0 {
                    self.line -= 1;
                    self.col = self.col.min(self.lines[self.line].len());
                }
            }
            CursorMove::Down => {
                if self.line + 1 < self.lines.len() {
                    self.line += 1;
                    self.col = self.col.min(self.lines[self.line].len());
                }
            }
            CursorMove::LineStart => {
                let indent = self.leading_whitespace(self.line).chars().count();
                if self.col != indent && indent < self.lines[self.line].len() {
                    self.col = indent;
                } else {
                    self.col = 0;
                }
            }
            CursorMove::LineEnd => {
                self.col = self.lines[self.line].len();
            }
            CursorMove::WordLeft => {
                self.col = prev_word_col(&self.lines[self.line], self.col);
            }
            CursorMove::WordRight => {
                self.col = next_word_col(&self.lines[self.line], self.col);
            }
            CursorMove::DocumentStart => {
                self.line = 0;
                self.col = 0;
            }
            CursorMove::DocumentEnd => {
                self.line = self.lines.len().saturating_sub(1);
                self.col = self.lines[self.line].len();
            }
            CursorMove::PageUp(_) | CursorMove::PageDown(_) => {}
        }
    }

    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn char_at(&self, line: usize, col: usize) -> Option<char> {
        self.lines.get(line)?.get(col).copied()
    }
}

fn prev_word_col(line: &[char], col: usize) -> usize {
    let mut i = col.min(line.len());
    while i > 0 && line[i - 1].is_whitespace() {
        i -= 1;
    }
    if i > 0 && (line[i - 1].is_alphanumeric() || line[i - 1] == '_') {
        while i > 0 && (line[i - 1].is_alphanumeric() || line[i - 1] == '_') {
            i -= 1;
        }
    } else {
        i = i.saturating_sub(1);
    }
    i
}

fn next_word_col(line: &[char], col: usize) -> usize {
    let mut i = col.min(line.len());
    while i < line.len() && line[i].is_whitespace() {
        i += 1;
    }
    if i < line.len() && (line[i].is_alphanumeric() || line[i] == '_') {
        while i < line.len() && (line[i].is_alphanumeric() || line[i] == '_') {
            i += 1;
        }
    } else if i < line.len() {
        i += 1;
    }
    i
}

pub fn can_auto_close_at(editor: &VirtualEditor, ch: char, language: LanguageId) -> bool {
    should_auto_close_pair(ch, editor.prev_char(), editor.next_char(), language)
}

pub fn can_skip_closing_at(editor: &VirtualEditor, ch: char, language: LanguageId) -> bool {
    should_skip_closing(ch, editor.prev_char(), editor.next_char(), language)
}

pub fn can_split_pair_at(editor: &VirtualEditor, language: LanguageId) -> bool {
    should_split_pair_on_enter(
        editor.prev_char(),
        editor.next_char(),
        &editor.current_line_prefix(),
        &editor.current_line_suffix(),
        language,
    )
}

pub fn auto_tag_after_gt(editor: &VirtualEditor, language: LanguageId) -> Option<String> {
    let prefix = editor.current_line_prefix();
    let suffix = editor.current_line_suffix();
    auto_close_tag_for_prefix(&prefix, &suffix, language)
}

pub fn remaining_has_matching_closer_on_same_line(
    chars: &[char],
    start_idx: usize,
    open: char,
    close: char,
) -> bool {
    if open == close {
        for &c in &chars[start_idx + 1..] {
            if c == '\n' {
                return false;
            }
            if c == close {
                return true;
            }
        }
        return false;
    }
    let mut depth = 1usize;
    for &c in &chars[start_idx + 1..] {
        if c == '\n' {
            return false;
        }
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return true;
            }
        }
    }
    false
}

pub fn next_non_ws_idx_on_line(chars: &[char], from_idx: usize) -> Option<usize> {
    let mut idx = from_idx;
    while idx < chars.len() {
        match chars[idx] {
            ' ' | '\t' => idx += 1,
            '\n' => return None,
            _ => return Some(idx),
        }
    }
    None
}

fn line_leading_ws_before(chars: &[char], idx: usize) -> Option<String> {
    let mut start = idx;
    while start > 0 && chars[start - 1] != '\n' {
        start -= 1;
    }
    if chars[start..idx].iter().any(|c| *c != ' ' && *c != '\t') {
        return None;
    }
    Some(chars[start..idx].iter().collect())
}

fn only_horizontal_ws_until_newline(chars: &[char], from_idx: usize) -> Option<usize> {
    let mut idx = from_idx;
    while idx < chars.len() {
        match chars[idx] {
            ' ' | '\t' => idx += 1,
            '\n' => return Some(idx),
            _ => return None,
        }
    }
    None
}

pub fn find_matching_multiline_closer(
    chars: &[char],
    zones: &[TextZone],
    open_idx: usize,
    open: char,
    close: char,
    expected_indent: &str,
) -> Option<usize> {
    if !matches!((open, close), ('{', '}') | ('(', ')') | ('[', ']')) {
        return None;
    }
    if zones.get(open_idx) != Some(&TextZone::Code) {
        return None;
    }
    let open_nl = only_horizontal_ws_until_newline(chars, open_idx + 1)?;
    let mut depth = 1usize;
    let mut saw_inner_newline = false;
    let mut idx = open_nl + 1;
    while idx < chars.len() {
        let ch = chars[idx];
        if ch == '\n' {
            saw_inner_newline = true;
            idx += 1;
            continue;
        }
        if zones.get(idx) == Some(&TextZone::Code) {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    if !saw_inner_newline {
                        return None;
                    }
                    let closer_indent = line_leading_ws_before(chars, idx)?;
                    return (closer_indent == expected_indent).then_some(idx);
                }
            }
        }
        idx += 1;
    }
    None
}

pub fn should_auto_pair_wrapping_opener(
    chars: &[char],
    zones: &[TextZone],
    open_idx: usize,
    open: char,
    close: char,
) -> bool {
    if !matches!((open, close), ('{', '}') | ('(', ')') | ('[', ']')) {
        return false;
    }
    if zones.get(open_idx) != Some(&TextZone::Code) {
        return false;
    }
    let Some(open_nl) = opening_line_has_unclosed_trailing_opener(chars, zones, open_idx) else {
        return false;
    };
    let mut depth = 1usize;
    let mut idx = open_idx + 1;
    while idx < open_nl {
        if zones.get(idx) == Some(&TextZone::Code) {
            if chars[idx] == open {
                depth += 1;
            } else if chars[idx] == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return false;
                }
            }
        }
        idx += 1;
    }
    let mut saw_inner_newline = false;
    let mut scan = open_nl + 1;
    while scan < chars.len() {
        let ch = chars[scan];
        if ch == '\n' {
            saw_inner_newline = true;
            scan += 1;
            continue;
        }
        if zones.get(scan) == Some(&TextZone::Code) {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    return saw_inner_newline;
                }
            }
        }
        scan += 1;
    }
    false
}

fn opening_line_has_unclosed_trailing_opener(
    chars: &[char],
    zones: &[TextZone],
    open_idx: usize,
) -> Option<usize> {
    let mut line_nl = open_idx + 1;
    while line_nl < chars.len() && chars[line_nl] != '\n' {
        line_nl += 1;
    }
    if line_nl >= chars.len() {
        return None;
    }
    let mut trailing = line_nl;
    while trailing > open_idx + 1 && matches!(chars[trailing - 1], ' ' | '\t') {
        trailing -= 1;
    }
    if trailing <= open_idx + 1 {
        return None;
    }
    let last_idx = trailing - 1;
    if zones.get(last_idx) != Some(&TextZone::Code)
        || !matches!(chars[last_idx], '{' | '(' | '[')
    {
        return None;
    }
    let mut stack: Vec<char> = Vec::new();
    for (idx, &ch) in chars.iter().enumerate().take(trailing).skip(open_idx + 1) {
        if zones.get(idx) != Some(&TextZone::Code) {
            continue;
        }
        match ch {
            '{' => stack.push('}'),
            '(' => stack.push(')'),
            '[' => stack.push(']'),
            '}' | ')' | ']' => {
                if stack.last() == Some(&ch) {
                    stack.pop();
                } else {
                    return None;
                }
            }
            _ => {}
        }
    }
    (!stack.is_empty()).then_some(line_nl)
}

fn tag_matches_at(chars: &[char], idx: usize, pattern: &[char]) -> bool {
    idx + pattern.len() <= chars.len() && chars[idx..idx + pattern.len()] == *pattern
}

fn is_open_tag_at(chars: &[char], idx: usize, tag_name: &[char]) -> bool {
    if chars.get(idx) != Some(&'<') {
        return false;
    }
    let name_start = idx + 1;
    if !tag_matches_at(chars, name_start, tag_name) {
        return false;
    }
    let after = name_start + tag_name.len();
    let Some(&boundary) = chars.get(after) else {
        return false;
    };
    if !matches!(boundary, '>' | ' ' | '\t' | '\n' | '/') {
        return false;
    }
    let mut scan = after;
    while scan < chars.len() {
        if chars[scan] == '>' {
            let mut back = scan;
            while back > after && matches!(chars[back - 1], ' ' | '\t') {
                back -= 1;
            }
            return back == after || chars[back - 1] != '/';
        }
        if chars[scan] == '<' {
            return false;
        }
        scan += 1;
    }
    false
}

pub fn find_matching_multiline_tag_close(
    chars: &[char],
    zones: &[TextZone],
    after_gt_idx: usize,
    close_tag: &str,
    expected_indent: &str,
) -> Option<usize> {
    let close_chars: Vec<char> = close_tag.chars().collect();
    if close_chars.len() < 4 || close_chars[0] != '<' || close_chars[1] != '/' {
        return None;
    }
    let tag_name = &close_chars[2..close_chars.len() - 1];
    let open_nl = only_horizontal_ws_until_newline(chars, after_gt_idx)?;
    let mut depth = 1usize;
    let mut saw_inner_newline = false;
    let mut idx = open_nl + 1;
    while idx < chars.len() {
        if chars[idx] == '\n' {
            saw_inner_newline = true;
            idx += 1;
            continue;
        }
        if zones.get(idx) == Some(&TextZone::Code) {
            if tag_matches_at(chars, idx, &close_chars) {
                depth -= 1;
                if depth == 0 {
                    if !saw_inner_newline {
                        return None;
                    }
                    let closer_indent = line_leading_ws_before(chars, idx)?;
                    return (closer_indent == expected_indent).then_some(idx);
                }
                idx += close_chars.len();
                continue;
            }
            if is_open_tag_at(chars, idx, tag_name) {
                depth += 1;
            }
        }
        idx += 1;
    }
    None
}

pub fn predicted_auto_indent(editor: &VirtualEditor) -> String {
    let leading = editor.leading_whitespace(editor.line);
    let prefix = editor.current_line_prefix();
    let trimmed = prefix.trim_end();
    let extra = if trimmed.ends_with('{') || trimmed.ends_with('[') || trimmed.ends_with('(') {
        indent_unit_for_tab_size(editor.tab_size())
    } else {
        ""
    };
    format!("{leading}{extra}")
}
