use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::constants::session::{
    SESSION_APPLICATION, SESSION_FILE_NAME, SESSION_ORGANIZATION, SESSION_QUALIFIER,
};
use crate::error::AppError;
use crate::models::session::WorkspaceSession;

pub fn resolve_session_file_path() -> Result<PathBuf, AppError> {
    let project_dirs =
        ProjectDirs::from(SESSION_QUALIFIER, SESSION_ORGANIZATION, SESSION_APPLICATION)
            .ok_or_else(|| {
                AppError::PathResolution("Could not determine configuration directory".to_string())
            })?;
    Ok(project_dirs.config_dir().join(SESSION_FILE_NAME))
}

pub fn load_workspace_session() -> Result<WorkspaceSession, AppError> {
    let session_path = resolve_session_file_path()?;
    load_workspace_session_from_path(&session_path)
}

pub fn save_workspace_session(session: &WorkspaceSession) -> Result<(), AppError> {
    let session_path = resolve_session_file_path()?;
    save_workspace_session_to_path(&session_path, session)
}

pub fn load_workspace_session_from_path(
    session_path: &Path,
) -> Result<WorkspaceSession, AppError> {
    if !session_path.is_file() {
        return Ok(WorkspaceSession::default());
    }

    let raw = fs::read_to_string(session_path)?;
    let mut session: WorkspaceSession = serde_json::from_str(&raw)?;
    session
        .recent_folders
        .retain(|folder| Path::new(folder).is_dir());

    let folder_valid = session
        .last_folder
        .as_deref()
        .is_some_and(|folder| Path::new(folder).is_dir());

    if !folder_valid {
        session.last_folder = None;
        session.open_tabs.clear();
        session.active_tab_path = None;
        return Ok(session);
    }

    session
        .open_tabs
        .retain(|tab| Path::new(&tab.path).is_file());

    let active_exists = session
        .active_tab_path
        .as_deref()
        .is_some_and(|active| session.open_tabs.iter().any(|tab| tab.path == active));

    if !active_exists {
        session.active_tab_path = session.open_tabs.first().map(|tab| tab.path.clone());
    }

    Ok(session)
}

pub fn save_workspace_session_to_path(
    session_path: &Path,
    session: &WorkspaceSession,
) -> Result<(), AppError> {
    if let Some(parent) = session_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let serialized = serde_json::to_string_pretty(session)?;
    fs::write(session_path, serialized.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::session::PersistedTab;
    use std::error::Error;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn create(label: &str) -> Result<Self, Box<dyn Error>> {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = std::env::temp_dir().join(format!("codify_session_{label}_{nanos}"));
            fs::create_dir_all(&path)?;
            Ok(Self { path })
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn saves_and_loads_valid_session_entries() -> Result<(), Box<dyn Error>> {
        let guard = TempDirGuard::create("roundtrip")?;
        let workspace_dir = guard.path.join("project");
        fs::create_dir_all(&workspace_dir)?;
        let file_a = workspace_dir.join("main.js");
        fs::write(&file_a, b"const a = 1;")?;
        let missing_file = workspace_dir.join("missing.js");

        let session_path = guard.path.join("config").join(SESSION_FILE_NAME);
        let original = WorkspaceSession {
            last_folder: Some(workspace_dir.to_string_lossy().into_owned()),
            open_tabs: vec![
                PersistedTab {
                    path: file_a.to_string_lossy().into_owned(),
                    is_preview: false,
                },
                PersistedTab {
                    path: missing_file.to_string_lossy().into_owned(),
                    is_preview: true,
                },
            ],
            active_tab_path: Some(missing_file.to_string_lossy().into_owned()),
            sidebar_width: Some(256),
            recent_folders: vec![workspace_dir.to_string_lossy().into_owned()],
            auto_save: true,
            show_welcome_on_startup: false,
        };

        save_workspace_session_to_path(&session_path, &original)?;
        let loaded = load_workspace_session_from_path(&session_path)?;

        assert_eq!(loaded.last_folder, original.last_folder);
        assert_eq!(loaded.open_tabs.len(), 1);
        assert_eq!(
            loaded.active_tab_path.as_deref(),
            Some(file_a.to_string_lossy().as_ref())
        );
        assert!(loaded.auto_save);
        assert!(!loaded.show_welcome_on_startup);
        Ok(())
    }
}
