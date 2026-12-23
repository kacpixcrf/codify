use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crate::models::workspace_search::{GlobalSearchMatch, QuickOpenEntry};

#[derive(Debug, Default)]
pub struct WorkspaceSearchState {
    pub quick_open_query: String,
    pub quick_open_entries: Vec<QuickOpenEntry>,
    pub quick_open_filtered: Vec<usize>,
    pub quick_open_selected: usize,
    pub quick_open_indexing: bool,
    pub quick_open_request_id: u64,
    pub quick_open_cancel: Option<Arc<AtomicBool>>,
    pub quick_open_needs_focus: bool,

    pub global_search_query: String,
    pub global_search_case_sensitive: bool,
    pub global_search_matches: Vec<GlobalSearchMatch>,
    pub global_search_truncated: bool,
    pub global_search_selected: usize,
    pub global_search_running: bool,
    pub global_search_request_id: u64,
    pub global_search_dirty_at: Option<Instant>,
    pub global_search_cancel: Option<Arc<AtomicBool>>,
    pub global_search_needs_focus: bool,

    pub go_to_line_input: String,
    pub go_to_line_error: Option<String>,
    pub go_to_line_needs_focus: bool,
}

impl WorkspaceSearchState {
    pub fn cancel_quick_open(&mut self) {
        if let Some(flag) = self.quick_open_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.quick_open_indexing = false;
    }

    pub fn cancel_global_search(&mut self) {
        if let Some(flag) = self.global_search_cancel.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.global_search_running = false;
    }

    pub fn next_quick_open_request(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel_quick_open();
        self.quick_open_request_id = self.quick_open_request_id.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.quick_open_cancel = Some(Arc::clone(&cancel));
        self.quick_open_indexing = true;
        (self.quick_open_request_id, cancel)
    }

    pub fn next_global_search_request(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel_global_search();
        self.global_search_request_id = self.global_search_request_id.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.global_search_cancel = Some(Arc::clone(&cancel));
        self.global_search_running = true;
        (self.global_search_request_id, cancel)
    }

    pub fn reset_for_folder_change(&mut self) {
        self.cancel_quick_open();
        self.cancel_global_search();
        self.quick_open_entries.clear();
        self.quick_open_filtered.clear();
        self.quick_open_selected = 0;
        self.global_search_matches.clear();
        self.global_search_truncated = false;
        self.global_search_selected = 0;
        self.global_search_dirty_at = None;
    }

    pub fn clamp_quick_open_selection(&mut self) {
        if self.quick_open_filtered.is_empty() {
            self.quick_open_selected = 0;
        } else {
            self.quick_open_selected = self
                .quick_open_selected
                .min(self.quick_open_filtered.len() - 1);
        }
    }

    pub fn clamp_global_search_selection(&mut self) {
        if self.global_search_matches.is_empty() {
            self.global_search_selected = 0;
        } else {
            self.global_search_selected = self
                .global_search_selected
                .min(self.global_search_matches.len() - 1);
        }
    }
}
