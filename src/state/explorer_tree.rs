use std::collections::BTreeSet;

use crate::constants::layout::TRASH_UNDO_HISTORY_LIMIT;
use crate::error::AppError;
use crate::models::explorer::{
    ExpandedPathSet, ExplorerClipboard, ExplorerUndoAction, FlattenedTreeRow, InlineInputMode,
    InlineInputState, TreeNode,
};
use crate::models::filesystem::DirectoryEntry;
use crate::services::filesystem::read_directory_entries;
use crate::utils::path::{extract_file_stem, is_same_or_descendant_path};

#[derive(Debug, Default)]
pub struct ExplorerTreeState {
    pub nodes: Vec<TreeNode>,
    pub expanded: ExpandedPathSet,
    pub selected_path: Option<String>,
    pub selected_paths: BTreeSet<String>,
    pub selection_anchor: Option<String>,
    pub inline_input: Option<InlineInputState>,
    pub clipboard: Option<ExplorerClipboard>,
    pub undo_stack: Vec<ExplorerUndoAction>,
    pub flattened_rows: Vec<FlattenedTreeRow>,
}

impl ExplorerTreeState {
    pub fn set_root_entries(&mut self, entries: Vec<DirectoryEntry>) -> Result<(), AppError> {
        self.nodes = entries
            .into_iter()
            .map(|entry| self.node_from_entry(entry))
            .collect();
        self.refresh_expanded_recursive(&mut self.nodes.clone())?;
        self.rebuild_flattened_rows();
        Ok(())
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.expanded.clear();
        self.clear_selection();
        self.inline_input = None;
        self.clipboard = None;
        self.flattened_rows.clear();
    }

    pub fn select_single(&mut self, path: String) {
        self.selected_paths.clear();
        self.selected_paths.insert(path.clone());
        self.selection_anchor = Some(path.clone());
        self.selected_path = Some(path);
    }

    pub fn set_selection(&mut self, paths: Vec<String>) {
        self.selected_paths.clear();
        let mut last = None;
        for path in paths {
            last = Some(path.clone());
            self.selected_paths.insert(path);
        }
        self.selection_anchor = last.clone();
        self.selected_path = last;
    }

    pub fn toggle_select(&mut self, path: String) {
        if self.selected_paths.contains(&path) {
            self.selected_paths.remove(&path);
            if self.selected_path.as_deref() == Some(path.as_str()) {
                self.selected_path = self.selected_paths.iter().next_back().cloned();
            }
        } else {
            self.selected_paths.insert(path.clone());
            self.selection_anchor = Some(path.clone());
            self.selected_path = Some(path);
        }
    }

    pub fn select_range_to(&mut self, target_path: String) {
        let Some(anchor) = self.selection_anchor.clone().or_else(|| self.selected_path.clone())
        else {
            self.select_single(target_path);
            return;
        };
        let anchor_idx = self.flattened_rows.iter().position(|row| row.path == anchor);
        let target_idx = self
            .flattened_rows
            .iter()
            .position(|row| row.path == target_path);
        let (Some(start), Some(end)) = (anchor_idx, target_idx) else {
            self.select_single(target_path);
            return;
        };
        let lo = start.min(end);
        let hi = start.max(end);
        self.selected_paths.clear();
        for row in &self.flattened_rows[lo..=hi] {
            self.selected_paths.insert(row.path.clone());
        }
        self.selection_anchor = Some(anchor);
        self.selected_path = Some(target_path);
    }

    pub fn clear_selection(&mut self) {
        self.selected_paths.clear();
        self.selected_path = None;
        self.selection_anchor = None;
    }

    pub fn select_all(&mut self) {
        let paths: Vec<String> = self
            .flattened_rows
            .iter()
            .map(|row| row.path.clone())
            .collect();
        self.set_selection(paths);
    }

    pub fn is_selected(&self, path: &str) -> bool {
        self.selected_paths.contains(path) || self.selected_path.as_deref() == Some(path)
    }

    pub fn selected_list(&self) -> Vec<String> {
        let mut ordered: Vec<String> = self
            .flattened_rows
            .iter()
            .filter(|row| self.is_selected(&row.path))
            .map(|row| row.path.clone())
            .collect();
        for path in &self.selected_paths {
            if !ordered.iter().any(|existing| existing == path) {
                ordered.push(path.clone());
            }
        }
        if let Some(ref primary) = self.selected_path
            && !ordered.iter().any(|existing| existing == primary)
        {
            ordered.push(primary.clone());
        }
        ordered
    }

    pub fn effective_selection(&self) -> Vec<String> {
        Self::normalize_top_level_paths(&self.selected_list())
    }

    pub fn selection_for_action(&self, target_path: &str) -> Vec<String> {
        if self.is_selected(target_path) {
            let selected = self.effective_selection();
            if selected.len() > 1 {
                return selected;
            }
        }
        vec![target_path.to_owned()]
    }

    pub fn clipboard_cuts_path(clipboard: Option<&ExplorerClipboard>, path: &str) -> bool {
        clipboard.is_some_and(|clip| {
            clip.is_cut()
                && clip
                    .paths
                    .iter()
                    .any(|cut| is_same_or_descendant_path(path, cut))
        })
    }

    pub fn is_cut_path(&self, path: &str) -> bool {
        Self::clipboard_cuts_path(self.clipboard.as_ref(), path)
    }

    pub fn clear_cut_clipboard(&mut self) -> bool {
        if self.clipboard.as_ref().is_some_and(ExplorerClipboard::is_cut) {
            self.clipboard = None;
            return true;
        }
        false
    }

    pub fn remove_from_selection_under(&mut self, ancestor: &str) {
        self.selected_paths
            .retain(|path| !is_same_or_descendant_path(path, ancestor));
        if self
            .selected_path
            .as_deref()
            .is_some_and(|sel| is_same_or_descendant_path(sel, ancestor))
        {
            self.selected_path = self.selected_paths.iter().next_back().cloned();
        }
        if self
            .selection_anchor
            .as_deref()
            .is_some_and(|anc| is_same_or_descendant_path(anc, ancestor))
        {
            self.selection_anchor = self.selected_path.clone();
        }
    }

    pub fn remove_from_clipboard_under(&mut self, ancestor: &str) {
        if let Some(ref mut clipboard) = self.clipboard {
            clipboard
                .paths
                .retain(|path| !is_same_or_descendant_path(path, ancestor));
            if clipboard.paths.is_empty() {
                self.clipboard = None;
            }
        }
    }

    pub fn normalize_top_level_paths(paths: &[String]) -> Vec<String> {
        let mut unique: Vec<String> = Vec::with_capacity(paths.len());
        for path in paths {
            if !unique.iter().any(|existing| existing == path) {
                unique.push(path.clone());
            }
        }
        unique
            .iter()
            .filter(|candidate| {
                !unique.iter().any(|other| {
                    other.as_str() != candidate.as_str()
                        && is_same_or_descendant_path(candidate, other)
                })
            })
            .cloned()
            .collect()
    }

    pub fn toggle_expand(&mut self, path: &str) -> Result<bool, AppError> {
        let next_state = !self.is_expanded(path);
        self.expanded.insert(path.to_owned(), next_state);
        Self::apply_expand_state(&mut self.nodes, path, next_state)?;
        self.rebuild_flattened_rows();
        Ok(next_state)
    }

    pub fn expand_path(&mut self, path: &str) -> Result<(), AppError> {
        self.expanded.insert(path.to_owned(), true);
        Self::apply_expand_state(&mut self.nodes, path, true)?;
        self.rebuild_flattened_rows();
        Ok(())
    }

    pub fn collapse_all(&mut self) {
        self.expanded.clear();
        Self::collapse_nodes(&mut self.nodes);
        self.rebuild_flattened_rows();
    }

    pub fn refresh_all(&mut self, root_path: Option<&str>) -> Result<(), AppError> {
        let Some(root) = root_path else {
            self.clear();
            return Ok(());
        };
        let root_entries = read_directory_entries(root)?;
        let mut new_nodes: Vec<TreeNode> = root_entries
            .into_iter()
            .map(|entry| self.node_from_entry(entry))
            .collect();
        self.refresh_expanded_children(&mut new_nodes)?;
        self.nodes = new_nodes;
        self.rebuild_flattened_rows();
        Ok(())
    }

    pub fn begin_inline_new_file(&mut self, parent_dir: String) {
        self.inline_input = Some(InlineInputState {
            mode: InlineInputMode::NewFile,
            parent_dir,
            target_path: None,
            value: String::new(),
            focus_requested: true,
            select_stem: false,
            is_dir: false,
        });
    }

    pub fn begin_inline_new_folder(&mut self, parent_dir: String) {
        self.inline_input = Some(InlineInputState {
            mode: InlineInputMode::NewFolder,
            parent_dir,
            target_path: None,
            value: String::new(),
            focus_requested: true,
            select_stem: false,
            is_dir: true,
        });
    }

    pub fn begin_inline_rename(
        &mut self,
        parent_dir: String,
        target_path: String,
        current_name: String,
        is_dir: bool,
    ) {
        let _ = extract_file_stem(&current_name);
        self.inline_input = Some(InlineInputState {
            mode: InlineInputMode::Rename,
            parent_dir,
            target_path: Some(target_path),
            value: current_name,
            focus_requested: true,
            select_stem: !is_dir,
            is_dir,
        });
    }

    pub fn cancel_inline_input(&mut self) {
        self.inline_input = None;
    }

    pub fn push_undo(&mut self, action: ExplorerUndoAction) {
        if self.undo_stack.len() >= TRASH_UNDO_HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(action);
    }

    pub fn pop_undo(&mut self) -> Option<ExplorerUndoAction> {
        self.undo_stack.pop()
    }

    pub fn is_expanded(&self, path: &str) -> bool {
        self.expanded.get(path).copied().unwrap_or(false)
    }

    pub fn rebuild_flattened_rows(&mut self) {
        self.flattened_rows.clear();
        let mut rows = Vec::new();
        Self::collect_rows(&self.nodes, 0, &mut rows);
        self.flattened_rows = rows;
    }

    fn node_from_entry(&self, entry: DirectoryEntry) -> TreeNode {
        let is_expanded = entry.is_dir && self.is_expanded(&entry.path);
        TreeNode {
            name: entry.name,
            path: entry.path,
            is_dir: entry.is_dir,
            is_expanded,
            is_loaded: false,
            children: Vec::new(),
        }
    }

    fn refresh_expanded_recursive(&mut self, nodes: &mut [TreeNode]) -> Result<(), AppError> {
        self.refresh_expanded_children(nodes)?;
        self.nodes = nodes.to_vec();
        Ok(())
    }

    fn refresh_expanded_children(&self, nodes: &mut [TreeNode]) -> Result<(), AppError> {
        for node in nodes.iter_mut() {
            if node.is_dir && self.is_expanded(&node.path) {
                node.is_expanded = true;
                if let Ok(entries) = read_directory_entries(&node.path) {
                    node.children = entries
                        .into_iter()
                        .map(|entry| self.node_from_entry(entry))
                        .collect();
                    node.is_loaded = true;
                    self.refresh_expanded_children(&mut node.children)?;
                }
            }
        }
        Ok(())
    }

    fn apply_expand_state(
        nodes: &mut [TreeNode],
        target_path: &str,
        expanded: bool,
    ) -> Result<bool, AppError> {
        for node in nodes.iter_mut() {
            if node.path == target_path && node.is_dir {
                node.is_expanded = expanded;
                if expanded && !node.is_loaded {
                    let entries = read_directory_entries(&node.path)?;
                    node.children = entries
                        .into_iter()
                        .map(|entry| TreeNode {
                            name: entry.name,
                            path: entry.path,
                            is_dir: entry.is_dir,
                            is_expanded: false,
                            is_loaded: false,
                            children: Vec::new(),
                        })
                        .collect();
                    node.is_loaded = true;
                }
                return Ok(true);
            }
            if node.is_dir
                && !node.children.is_empty()
                && Self::apply_expand_state(&mut node.children, target_path, expanded)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn collapse_nodes(nodes: &mut [TreeNode]) {
        for node in nodes.iter_mut() {
            node.is_expanded = false;
            if !node.children.is_empty() {
                Self::collapse_nodes(&mut node.children);
            }
        }
    }

    fn collect_rows(nodes: &[TreeNode], depth: usize, rows: &mut Vec<FlattenedTreeRow>) {
        for node in nodes {
            rows.push(FlattenedTreeRow {
                path: node.path.clone(),
                name: node.name.clone(),
                is_dir: node.is_dir,
                is_expanded: node.is_expanded,
                depth,
            });
            if node.is_dir && node.is_expanded {
                Self::collect_rows(&node.children, depth + 1, rows);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_and_collapses_tree_rows() -> Result<(), AppError> {
        let mut state = ExplorerTreeState {
            nodes: vec![TreeNode {
                name: "src".to_owned(),
                path: "/tmp/src".to_owned(),
                is_dir: true,
                is_expanded: true,
                is_loaded: true,
                children: vec![TreeNode {
                    name: "main.js".to_owned(),
                    path: "/tmp/src/main.js".to_owned(),
                    is_dir: false,
                    is_expanded: false,
                    is_loaded: false,
                    children: Vec::new(),
                }],
            }],
            ..Default::default()
        };
        state.expanded.insert("/tmp/src".to_owned(), true);
        state.rebuild_flattened_rows();
        assert_eq!(state.flattened_rows.len(), 2);
        assert_eq!(state.flattened_rows[1].depth, 1);

        state.collapse_all();
        assert_eq!(state.flattened_rows.len(), 1);
        Ok(())
    }

    #[test]
    fn enforces_undo_history_limit() {
        use crate::models::filesystem::TrashedEntry;

        let mut state = ExplorerTreeState::default();
        for idx in 0..(TRASH_UNDO_HISTORY_LIMIT + 4) {
            state.push_undo(ExplorerUndoAction::TrashDelete(TrashedEntry {
                original_path: format!("/tmp/file-{idx}.js"),
                trash_file_path: None,
                trash_info_path: None,
            }));
        }
        assert_eq!(state.undo_stack.len(), TRASH_UNDO_HISTORY_LIMIT);
        let popped = state.pop_undo();
        assert!(matches!(
            popped,
            Some(ExplorerUndoAction::TrashDelete(entry))
                if entry.original_path.ends_with(&format!("file-{}.js", TRASH_UNDO_HISTORY_LIMIT + 3))
        ));
    }

    #[test]
    fn supports_multi_select_deduplication_and_cut_descendants() {
        use crate::models::explorer::ExplorerClipboardMode;

        let mut state = ExplorerTreeState::default();
        state.select_single("/root/a.js".to_owned());
        state.toggle_select("/root/dir".to_owned());
        state.toggle_select("/root/dir/nested.js".to_owned());
        assert!(state.is_selected("/root/a.js"));
        assert!(state.is_selected("/root/dir"));
        assert!(state.is_selected("/root/dir/nested.js"));

        let top_level = state.effective_selection();
        assert_eq!(top_level, vec!["/root/a.js", "/root/dir"]);

        state.toggle_select("/root/a.js".to_owned());
        assert!(!state.is_selected("/root/a.js"));
        assert!(state.is_selected("/root/dir"));

        state.clipboard = Some(ExplorerClipboard {
            paths: vec!["/root/dir".to_owned()],
            mode: ExplorerClipboardMode::Cut,
        });
        assert!(state.is_cut_path("/root/dir"));
        assert!(state.is_cut_path("/root/dir/nested.js"));
        assert!(!state.is_cut_path("/root/a.js"));
        assert!(state.clear_cut_clipboard());
        assert!(!state.is_cut_path("/root/dir"));
    }

    #[test]
    fn shift_click_range_selection_works_forward_and_backward() {
        let mut state = ExplorerTreeState {
            nodes: vec![
                TreeNode {
                    name: "a.rs".to_owned(),
                    path: "/root/a.rs".to_owned(),
                    is_dir: false,
                    is_expanded: false,
                    is_loaded: false,
                    children: Vec::new(),
                },
                TreeNode {
                    name: "b.rs".to_owned(),
                    path: "/root/b.rs".to_owned(),
                    is_dir: false,
                    is_expanded: false,
                    is_loaded: false,
                    children: Vec::new(),
                },
                TreeNode {
                    name: "c.rs".to_owned(),
                    path: "/root/c.rs".to_owned(),
                    is_dir: false,
                    is_expanded: false,
                    is_loaded: false,
                    children: Vec::new(),
                },
                TreeNode {
                    name: "d.rs".to_owned(),
                    path: "/root/d.rs".to_owned(),
                    is_dir: false,
                    is_expanded: false,
                    is_loaded: false,
                    children: Vec::new(),
                },
            ],
            ..Default::default()
        };
        state.rebuild_flattened_rows();

        state.select_single("/root/b.rs".to_owned());
        state.select_range_to("/root/d.rs".to_owned());
        assert!(!state.is_selected("/root/a.rs"));
        assert!(state.is_selected("/root/b.rs"));
        assert!(state.is_selected("/root/c.rs"));
        assert!(state.is_selected("/root/d.rs"));

        state.select_range_to("/root/a.rs".to_owned());
        assert!(state.is_selected("/root/a.rs"));
        assert!(state.is_selected("/root/b.rs"));
        assert!(!state.is_selected("/root/c.rs"));
        assert!(!state.is_selected("/root/d.rs"));
    }
}
