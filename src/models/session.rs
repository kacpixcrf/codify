use serde::{Deserialize, Serialize};

fn default_show_welcome() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTab {
    pub path: String,
    pub is_preview: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSession {
    pub last_folder: Option<String>,
    #[serde(default)]
    pub open_tabs: Vec<PersistedTab>,
    pub active_tab_path: Option<String>,
    pub sidebar_width: Option<u32>,
    #[serde(default)]
    pub recent_folders: Vec<String>,
    #[serde(default)]
    pub auto_save: bool,
    #[serde(default = "default_show_welcome")]
    pub show_welcome_on_startup: bool,
}

impl Default for WorkspaceSession {
    fn default() -> Self {
        Self {
            last_folder: None,
            open_tabs: Vec::new(),
            active_tab_path: None,
            sidebar_width: None,
            recent_folders: Vec::new(),
            auto_save: false,
            show_welcome_on_startup: true,
        }
    }
}
