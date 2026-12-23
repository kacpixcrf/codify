use crate::editor::buffer::EditorBuffer;
use crate::editor::search_engine::{SearchQueryOptions, compute_matches};
use crate::i18n::en::{FIND_COUNT_SEPARATOR, FIND_NO_RESULTS};
use crate::models::search::{SearchMatchRange, SelectionRange};

#[derive(Debug, Default)]
pub struct FindReplaceState {
    pub is_open: bool,
    pub show_replace: bool,
    pub query: String,
    pub replace_value: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub in_selection: bool,
    pub preserve_case: bool,
    pub selection_scope: Option<SelectionRange>,
    pub matches: Vec<SearchMatchRange>,
    pub active_match_index: Option<usize>,
    pub error_message: Option<String>,
    pub focus_find_requested: bool,
    pub focus_replace_requested: bool,
}

impl FindReplaceState {
    pub fn open_find(&mut self, buffer: &EditorBuffer) {
        self.is_open = true;
        self.show_replace = false;
        self.focus_find_requested = true;
        self.seed_from_selection(buffer);
        self.recompute(buffer);
    }

    pub fn open_replace(&mut self, buffer: &EditorBuffer) {
        self.is_open = true;
        self.show_replace = true;
        self.focus_find_requested = true;
        self.seed_from_selection(buffer);
        self.recompute(buffer);
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.in_selection = false;
        self.selection_scope = None;
        self.matches.clear();
        self.active_match_index = None;
        self.error_message = None;
    }

    pub fn toggle_in_selection(&mut self, buffer: &EditorBuffer) {
        self.in_selection = !self.in_selection;
        if self.in_selection {
            self.selection_scope = buffer.selection_range();
        } else {
            self.selection_scope = None;
        }
        self.recompute(buffer);
    }

    pub fn recompute(&mut self, buffer: &EditorBuffer) {
        if !self.is_open || self.query.is_empty() {
            self.matches.clear();
            self.active_match_index = None;
            self.error_message = None;
            return;
        }

        let text = buffer.text_string();
        let opts = SearchQueryOptions {
            query: &self.query,
            match_case: self.match_case,
            whole_word: self.whole_word,
            use_regex: self.use_regex,
            in_selection: self.in_selection,
            selection_scope: self.selection_scope,
        };

        match compute_matches(&text, &opts) {
            Ok(found) => {
                self.error_message = None;
                self.matches = found;
                if self.matches.is_empty() {
                    self.active_match_index = None;
                } else {
                    let cursor = buffer.cursor_char();
                    let nearest = self
                        .matches
                        .iter()
                        .position(|m| m.start_char >= cursor)
                        .unwrap_or(0);
                    self.active_match_index = Some(nearest);
                }
            }
            Err(err) => {
                self.matches.clear();
                self.active_match_index = None;
                self.error_message = Some(err);
            }
        }
    }

    pub fn step_next(&mut self) -> Option<SearchMatchRange> {
        if self.matches.is_empty() {
            return None;
        }
        let next = match self.active_match_index {
            Some(idx) => (idx + 1) % self.matches.len(),
            None => 0,
        };
        self.active_match_index = Some(next);
        self.matches.get(next).copied()
    }

    pub fn step_prev(&mut self) -> Option<SearchMatchRange> {
        if self.matches.is_empty() {
            return None;
        }
        let prev = match self.active_match_index {
            Some(0) | None => self.matches.len() - 1,
            Some(idx) => idx - 1,
        };
        self.active_match_index = Some(prev);
        self.matches.get(prev).copied()
    }

    pub fn current_match(&self) -> Option<SearchMatchRange> {
        self.active_match_index
            .and_then(|idx| self.matches.get(idx).copied())
    }

    pub fn counter_label(&self) -> String {
        if self.query.is_empty() {
            return FIND_NO_RESULTS.to_owned();
        }
        if self.matches.is_empty() {
            return FIND_NO_RESULTS.to_owned();
        }
        let active = self.active_match_index.map_or(1, |idx| idx + 1);
        format!("{} {} {}", active, FIND_COUNT_SEPARATOR, self.matches.len())
    }

    fn seed_from_selection(&mut self, buffer: &EditorBuffer) {
        if let Some(range) = buffer.selection_range() {
            let selected = buffer.selected_text();
            if !selected.is_empty() && !selected.contains('\n') {
                self.query = selected;
                self.in_selection = false;
                self.selection_scope = None;
            } else if selected.contains('\n') {
                self.in_selection = true;
                self.selection_scope = Some(range);
            }
        }
    }
}
