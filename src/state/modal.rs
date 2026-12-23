use crate::models::settings::SettingsCategory;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingCloseAction {
    CloseTab(usize),
    CloseTabSet,
    CloseFolder,
    CloseWindow,
    ExitApp,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ActiveModal {
    #[default]
    None,
    UnsavedChanges {
        tab_index: usize,
        file_name: String,
        remaining_tabs: Vec<usize>,
        action: PendingCloseAction,
        focused_button: usize,
    },
    DeleteConfirm {
        target_paths: Vec<String>,
        target_name: String,
        permanent: bool,
        focused_button: usize,
    },
    Settings {
        category: SettingsCategory,
    },
    QuickOpen,
    GlobalSearch,
    GoToLine,
}

impl ActiveModal {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn focus_next(&mut self) {
        match self {
            Self::None
            | Self::Settings { .. }
            | Self::QuickOpen
            | Self::GlobalSearch
            | Self::GoToLine => {}
            Self::UnsavedChanges { focused_button, .. } => {
                *focused_button = (*focused_button + 1) % 3;
            }
            Self::DeleteConfirm { focused_button, .. } => {
                *focused_button = (*focused_button + 1) % 2;
            }
        }
    }

    pub fn focus_prev(&mut self) {
        match self {
            Self::None
            | Self::Settings { .. }
            | Self::QuickOpen
            | Self::GlobalSearch
            | Self::GoToLine => {}
            Self::UnsavedChanges { focused_button, .. } => {
                *focused_button = (*focused_button + 2) % 3;
            }
            Self::DeleteConfirm { focused_button, .. } => {
                *focused_button = (*focused_button + 1) % 2;
            }
        }
    }
}
