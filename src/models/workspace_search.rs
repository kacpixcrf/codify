#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickOpenEntry {
    pub path: String,
    pub rel_path: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalSearchMatch {
    pub path: String,
    pub rel_path: String,
    pub line_1_based: usize,
    pub col_1_based: usize,
    pub line_preview: String,
    pub match_start_char: usize,
    pub match_len_char: usize,
}

#[derive(Debug, Clone)]
pub enum WorkspaceSearchEvent {
    QuickOpenIndexed {
        request_id: u64,
        entries: Vec<QuickOpenEntry>,
    },
    GlobalSearchFinished {
        request_id: u64,
        matches: Vec<GlobalSearchMatch>,
        truncated: bool,
    },
}

#[derive(Debug, Clone)]
pub enum WatcherEvent {
    TreeChanged,
    FileChanged(String),
    FileRemoved(String),
    Error(String),
}
