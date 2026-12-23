use std::collections::BTreeMap;

use crate::models::filesystem::TrashedEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityTab {
    Explorer,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplorerClipboardMode {
    Cut,
    Copy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorerClipboard {
    pub paths: Vec<String>,
    pub mode: ExplorerClipboardMode,
}

impl ExplorerClipboard {
    pub fn is_cut(&self) -> bool {
        self.mode == ExplorerClipboardMode::Cut
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplorerUndoAction {
    TrashDelete(TrashedEntry),
    CreateCopies { created_paths: Vec<String> },
    MoveEntries { moves: Vec<(String, String)> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineInputMode {
    NewFile,
    NewFolder,
    Rename,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineInputState {
    pub mode: InlineInputMode,
    pub parent_dir: String,
    pub target_path: Option<String>,
    pub value: String,
    pub focus_requested: bool,
    pub select_stem: bool,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextTargetKind {
    File,
    Folder,
    Root,
    Empty,
}

#[derive(Debug, Clone)]
pub struct TreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_expanded: bool,
    pub is_loaded: bool,
    pub children: Vec<TreeNode>,
}

#[derive(Debug, Clone)]
pub struct FlattenedTreeRow {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub is_expanded: bool,
    pub depth: usize,
}

pub type ExpandedPathSet = BTreeMap<String, bool>;
