use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use crate::models::agent::{
    AgentCompletionTarget, AgentConfig, AgentJobResult, ExtractedQuestion,
};
use crate::models::editor::LanguageId;
use crate::models::startup::{StartupEvent, StartupTabData, StartupWorkspaceData};
use crate::models::updater::UpdateEvent;
use crate::models::workspace_search::{WatcherEvent, WorkspaceSearchEvent};
use crate::services::agent::{
    CompletionJobInput, complete_with_fallback, fetch_models, load_agent_config,
};
use crate::services::dialogs::DialogResponse;
use crate::services::filesystem::{open_workspace_root, read_file_content};
use crate::services::session::load_workspace_session;
use crate::services::settings::load_app_settings;
use crate::services::updater::check_and_install;
use crate::state::workspace::WorkspaceState;

pub struct BackgroundTasks {
    startup_tx: Sender<StartupEvent>,
    startup_rx: Receiver<StartupEvent>,
    dialog_tx: Sender<DialogResponse>,
    dialog_rx: Receiver<DialogResponse>,
    agent_tx: Sender<AgentJobResult>,
    agent_rx: Receiver<AgentJobResult>,
    updater_tx: Sender<UpdateEvent>,
    updater_rx: Receiver<UpdateEvent>,
    search_tx: Sender<WorkspaceSearchEvent>,
    search_rx: Receiver<WorkspaceSearchEvent>,
    watcher_tx: Sender<WatcherEvent>,
    watcher_rx: Receiver<WatcherEvent>,
}

impl Default for BackgroundTasks {
    fn default() -> Self {
        Self::new()
    }
}

impl BackgroundTasks {
    pub fn new() -> Self {
        let (startup_tx, startup_rx) = mpsc::channel();
        let (dialog_tx, dialog_rx) = mpsc::channel();
        let (agent_tx, agent_rx) = mpsc::channel();
        let (updater_tx, updater_rx) = mpsc::channel();
        let (search_tx, search_rx) = mpsc::channel();
        let (watcher_tx, watcher_rx) = mpsc::channel();
        Self {
            startup_tx,
            startup_rx,
            dialog_tx,
            dialog_rx,
            agent_tx,
            agent_rx,
            updater_tx,
            updater_rx,
            search_tx,
            search_rx,
            watcher_tx,
            watcher_rx,
        }
    }

    pub fn startup_sender(&self) -> Sender<StartupEvent> {
        self.startup_tx.clone()
    }

    pub fn dialog_sender(&self) -> Sender<DialogResponse> {
        self.dialog_tx.clone()
    }

    pub fn agent_sender(&self) -> Sender<AgentJobResult> {
        self.agent_tx.clone()
    }

    pub fn updater_sender(&self) -> Sender<UpdateEvent> {
        self.updater_tx.clone()
    }

    pub fn search_sender(&self) -> Sender<WorkspaceSearchEvent> {
        self.search_tx.clone()
    }

    pub fn watcher_sender(&self) -> Sender<WatcherEvent> {
        self.watcher_tx.clone()
    }

    pub fn poll(&self, state: &mut WorkspaceState) -> bool {
        let mut received_any = false;
        while let Ok(startup_event) = self.startup_rx.try_recv() {
            received_any = true;
            state.apply_startup_event(startup_event);
        }

        while let Ok(response) = self.dialog_rx.try_recv() {
            received_any = true;
            match response {
                DialogResponse::OpenFolder(Some(path)) => {
                    state.open_folder(&path.to_string_lossy());
                }
                DialogResponse::OpenFile(Some(path)) => {
                    state.open_file_path(&path.to_string_lossy(), true);
                }
                DialogResponse::CreateNewFile(Some(path)) => {
                    state.create_and_open_file(&path.to_string_lossy());
                }
                DialogResponse::SaveAs {
                    tab_id,
                    path: Some(path),
                } => {
                    state.complete_save_as(&tab_id, path.to_string_lossy().into_owned());
                }
                DialogResponse::SaveAs { tab_id, path: None } => {
                    state.cancel_pending_save_as(&tab_id);
                }
                DialogResponse::OpenFolder(None)
                | DialogResponse::OpenFile(None)
                | DialogResponse::CreateNewFile(None) => {}
            }
        }

        while let Ok(agent_result) = self.agent_rx.try_recv() {
            received_any = true;
            state.apply_agent_job_result(agent_result);
        }

        while let Ok(update_event) = self.updater_rx.try_recv() {
            received_any = true;
            state.apply_update_event(update_event);
        }

        while let Ok(search_event) = self.search_rx.try_recv() {
            received_any = true;
            state.apply_search_event(search_event);
        }

        while let Ok(watcher_event) = self.watcher_rx.try_recv() {
            received_any = true;
            state.apply_watcher_event(watcher_event);
        }

        received_any
    }
}

pub fn spawn_startup_load(
    tx: Sender<StartupEvent>,
    ctx: egui::Context,
    is_fresh_window: bool,
    launch_paths: Vec<PathBuf>,
) {
    thread::spawn(move || {
        let settings = load_app_settings().unwrap_or_default();
        let _ = tx.send(StartupEvent::SettingsLoaded(settings));
        ctx.request_repaint();

        let agent_config = load_agent_config().unwrap_or_default();
        let _ = tx.send(StartupEvent::AgentConfigLoaded(agent_config));
        ctx.request_repaint();

        let session = load_workspace_session().unwrap_or_default();
        let mut workspace = StartupWorkspaceData::default();
        if !is_fresh_window
            && let Some(last_folder) = session.last_folder.as_deref()
            && let Ok(root) = open_workspace_root(last_folder)
        {
            for persisted in &session.open_tabs {
                if let Ok(content) = read_file_content(&persisted.path) {
                    workspace.open_tabs.push(StartupTabData {
                        path: persisted.path.clone(),
                        content,
                        is_pinned: !persisted.is_preview,
                    });
                }
            }
            workspace.root = Some(root);
        }

        for launch_path in launch_paths {
            let path_str = launch_path.to_string_lossy().into_owned();
            if workspace.open_tabs.iter().any(|tab| tab.path == path_str) {
                workspace.active_launch_path = Some(path_str);
                continue;
            }
            if workspace.launch_tabs.iter().any(|tab| tab.path == path_str) {
                workspace.active_launch_path = Some(path_str);
                continue;
            }
            if let Ok(content) = read_file_content(&path_str) {
                workspace.active_launch_path = Some(path_str.clone());
                workspace.launch_tabs.push(StartupTabData {
                    path: path_str,
                    content,
                    is_pinned: true,
                });
            }
        }

        let _ = tx.send(StartupEvent::SessionAndWorkspaceLoaded { session, workspace });
        ctx.request_repaint();
    });
}

pub fn spawn_update_check(tx: Sender<UpdateEvent>, ctx: egui::Context, silent: bool) {
    thread::spawn(move || {
        check_and_install(silent, move |event| {
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    });
}

pub fn spawn_agent_test_models(
    tx: Sender<AgentJobResult>,
    ctx: egui::Context,
    base_url: String,
    api_key: String,
) {
    thread::spawn(move || {
        let result = fetch_models(&base_url, &api_key);
        let _ = tx.send(AgentJobResult::ModelsLoaded(result));
        ctx.request_repaint();
    });
}

pub struct AgentCompletionRequest {
    pub request_id: u64,
    pub cancel_flag: Arc<AtomicBool>,
    pub config: AgentConfig,
    pub extracted: ExtractedQuestion,
    pub language: LanguageId,
    pub tab_size: usize,
    pub cooldowns: HashMap<String, Instant>,
    pub target: AgentCompletionTarget,
}

pub fn spawn_agent_completion(
    tx: Sender<AgentJobResult>,
    ctx: egui::Context,
    mut job: AgentCompletionRequest,
) {
    thread::spawn(move || {
        let mut unavailable_models = Vec::new();
        let result = complete_with_fallback(
            CompletionJobInput {
                config: &job.config,
                extracted: &job.extracted,
                language: job.language,
                tab_size: job.tab_size,
            },
            &mut job.cooldowns,
            &mut unavailable_models,
            &job.cancel_flag,
        );
        let _ = tx.send(AgentJobResult::CompletionFinished {
            request_id: job.request_id,
            target: job.target,
            result,
            cooldowns: job.cooldowns,
            unavailable_models,
        });
        ctx.request_repaint();
    });
}
