use crate::models::agent::AgentConfig;
use crate::models::filesystem::{FileContent, WorkspaceRoot};
use crate::models::session::WorkspaceSession;
use crate::models::settings::AppSettings;

#[derive(Debug)]
pub struct StartupTabData {
    pub path: String,
    pub content: FileContent,
    pub is_pinned: bool,
}

#[derive(Debug, Default)]
pub struct StartupWorkspaceData {
    pub root: Option<WorkspaceRoot>,
    pub open_tabs: Vec<StartupTabData>,
    pub launch_tabs: Vec<StartupTabData>,
    pub active_launch_path: Option<String>,
}

#[derive(Debug)]
pub enum StartupEvent {
    SettingsLoaded(AppSettings),
    AgentConfigLoaded(AgentConfig),
    SessionAndWorkspaceLoaded {
        session: WorkspaceSession,
        workspace: StartupWorkspaceData,
    },
}
