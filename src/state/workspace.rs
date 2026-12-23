use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use crate::constants::editor::{FONT_SIZE_EDITOR_STEP, TAB_SIZE, TAB_SIZE_LARGE};
use crate::constants::filesystem::SELF_WRITE_IGNORE_MS;
use crate::constants::layout::{
    AUTO_SAVE_DEBOUNCE_MS, RECENT_FOLDERS_LIMIT, SESSION_SAVE_DEBOUNCE_MS, SIDEBAR_DEFAULT_WIDTH,
    SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH,
};
use crate::editor::agent_context::{prepare_insertion_text, resolve_fallback_insert_char};
use crate::editor::agent_typing::{TypingPlanMeta, TypingSession, TypingTickOutcome};
use crate::editor::buffer::{EditorBuffer, LineEnding};
use crate::editor::highlighter::DocumentHighlightCache;
use crate::editor::search_engine::apply_preserve_case;
use crate::error::AppError;
use crate::i18n::en::{
    AGENT_STATUS_CACHE_CLEARED, AGENT_STATUS_NO_TAB, AGENT_TOAST_TITLE_ANSWER_INSERTED,
    AGENT_TOAST_TITLE_CACHE_CLEARED, AGENT_TOAST_TITLE_MODELS_LOADED, AGENT_TOAST_TITLE_NOTICE,
    ERROR_INVALID_ENTRY_NAME, GO_TO_LINE_INVALID, MODAL_DELETE_ITEMS_SUFFIX, TOAST_TITLE_ERROR,
    UPDATE_STATUS_RESTARTING_PREFIX, UPDATE_STATUS_UP_TO_DATE, UPDATE_TOAST_TITLE_AVAILABLE,
    UPDATE_TOAST_TITLE_ERROR, UPDATE_TOAST_TITLE_UP_TO_DATE, WATCHER_TOAST_DESC_MODIFIED,
    WATCHER_TOAST_DESC_REMOVED_CLEAN, WATCHER_TOAST_DESC_REMOVED_DIRTY, WATCHER_TOAST_TITLE_ERROR,
    WATCHER_TOAST_TITLE_MODIFIED, WATCHER_TOAST_TITLE_REMOVED,
};
use crate::models::agent::AgentJobResult;
use crate::models::explorer::{
    ActivityTab, ExplorerClipboard, ExplorerClipboardMode, ExplorerUndoAction, InlineInputMode,
};
use crate::models::filesystem::{TrashedEntry, WorkspaceRoot};
use crate::models::session::WorkspaceSession;
use crate::models::settings::{AppSettings, SettingKey, SettingsCategory};
use crate::models::startup::StartupEvent;
use crate::models::toast::ToastKind;
use crate::models::updater::{UpdateEvent, UpdatePhase};
use crate::models::workspace_search::{WatcherEvent, WorkspaceSearchEvent};
use crate::services::agent::{save_agent_config, summarize_agent_error};
use crate::services::file_ops::{
    copy_entry, create_file, create_folder, delete_entry, move_entry, rename_entry,
    restore_trashed_entry,
};
use crate::services::filesystem::{
    open_workspace_root, read_file_content, write_file_content,
};
use crate::services::session::save_workspace_session;
use crate::services::settings::save_app_settings;
use crate::services::workspace_search::filter_quick_open_entries;
use crate::state::agent::AgentState;
use crate::state::explorer_tree::ExplorerTreeState;
use crate::state::menus::MenuOverlayState;
use crate::state::modal::{ActiveModal, PendingCloseAction};
use crate::state::search::FindReplaceState;
use crate::state::startup::StartupState;
use crate::state::tabs::TabManager;
use crate::state::toast::ToastState;
use crate::state::updater::UpdaterState;
use crate::state::workspace_search::WorkspaceSearchState;
use crate::utils::path::get_parent_dir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsavedChoice {
    Save,
    DontSave,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveAsRequest {
    pub tab_id: String,
    pub initial_dir: Option<String>,
    pub default_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCloseAfterSaveAs {
    pub tab_id: String,
    pub remaining_tab_ids: Vec<String>,
    pub action: PendingCloseAction,
}

#[derive(Debug)]
pub struct WorkspaceState {
    pub root: Option<WorkspaceRoot>,
    pub explorer: ExplorerTreeState,
    pub tabs: TabManager,
    pub find: FindReplaceState,
    pub modal: ActiveModal,
    pub menus: MenuOverlayState,
    pub recent_folders: Vec<String>,
    pub recent_files: Vec<String>,
    pub activity_tab: ActivityTab,
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
    pub is_dragging_sidebar: bool,
    pub pending_pointer_release: bool,
    pub auto_save: bool,
    pub show_welcome_on_startup: bool,
    pub settings: AppSettings,
    pub settings_dirty: bool,
    pub agent: AgentState,
    pub updater: UpdaterState,
    pub theme_dirty: bool,
    pub font_atlas_epoch: u64,
    pub is_maximized: bool,
    pub should_close_window: bool,
    pub should_exit_app: bool,
    pub toasts: ToastState,
    pub startup: StartupState,
    pub session_dirty_at: Option<Instant>,
    pub auto_save_dirty_at: Option<Instant>,
    pub agent_config_dirty_at: Option<Instant>,
    pub pending_scroll_to_match: bool,
    pub pending_scroll_to_cursor_tab: Option<String>,
    pub pending_editor_focus: bool,
    pub pending_close_after_save_as: Option<PendingCloseAfterSaveAs>,
    pub search: WorkspaceSearchState,
    pub recent_self_writes: HashMap<String, Instant>,
    pub externally_modified_warned: BTreeSet<String>,
    pub watcher_needs_sync: bool,
    pub watcher_error_shown: bool,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            root: None,
            explorer: ExplorerTreeState::default(),
            tabs: TabManager::default(),
            find: FindReplaceState::default(),
            modal: ActiveModal::None,
            menus: MenuOverlayState::default(),
            recent_folders: Vec::new(),
            recent_files: Vec::new(),
            activity_tab: ActivityTab::Explorer,
            sidebar_visible: true,
            sidebar_width: SIDEBAR_DEFAULT_WIDTH,
            is_dragging_sidebar: false,
            pending_pointer_release: false,
            auto_save: false,
            show_welcome_on_startup: true,
            settings: AppSettings::default(),
            settings_dirty: false,
            agent: AgentState::default(),
            updater: UpdaterState::default(),
            theme_dirty: false,
            font_atlas_epoch: 0,
            is_maximized: false,
            should_close_window: false,
            should_exit_app: false,
            toasts: ToastState::default(),
            startup: StartupState::default(),
            session_dirty_at: None,
            auto_save_dirty_at: None,
            agent_config_dirty_at: None,
            pending_scroll_to_match: false,
            pending_scroll_to_cursor_tab: None,
            pending_editor_focus: false,
            pending_close_after_save_as: None,
            search: WorkspaceSearchState::default(),
            recent_self_writes: HashMap::new(),
            externally_modified_warned: BTreeSet::new(),
            watcher_needs_sync: false,
            watcher_error_shown: false,
        }
    }
}

impl WorkspaceState {
    pub fn apply_startup_event(&mut self, event: StartupEvent) {
        match event {
            StartupEvent::SettingsLoaded(settings) => {
                self.settings = settings;
                self.theme_dirty = true;
                self.startup.mark_settings_loaded();
            }
            StartupEvent::AgentConfigLoaded(config) => {
                self.agent.config = config;
                self.startup.mark_agent_config_loaded();
            }
            StartupEvent::SessionAndWorkspaceLoaded { session, workspace } => {
                self.recent_folders = session.recent_folders;
                self.auto_save = session.auto_save;
                self.show_welcome_on_startup = session.show_welcome_on_startup;
                self.sidebar_width = session
                    .sidebar_width
                    .map(|width| width as f32)
                    .unwrap_or(SIDEBAR_DEFAULT_WIDTH)
                    .clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);

                if let Some(root) = workspace.root {
                    let _ = self.explorer.set_root_entries(root.entries.clone());
                    self.root = Some(root);

                    for tab in workspace.open_tabs {
                        let _ = self
                            .tabs
                            .open_file(tab.path.clone(), tab.content, tab.is_pinned);
                        self.record_recent_file(&tab.path);
                    }

                    if let Some(active_path) = session.active_tab_path
                        && let Some(idx) = self.tabs.find_by_path(&active_path)
                    {
                        self.tabs.active_index = Some(idx);
                    }
                }

                for tab in workspace.launch_tabs {
                    let _ = self.tabs.open_file(tab.path.clone(), tab.content, true);
                    self.record_recent_file(&tab.path);
                }

                if let Some(active_launch_path) = workspace.active_launch_path
                    && let Some(idx) = self.tabs.find_by_path(&active_launch_path)
                {
                    self.tabs.pin_tab(idx);
                    self.tabs.active_index = Some(idx);
                    self.record_recent_file(&active_launch_path);
                    self.mark_session_dirty();
                }

                if self.tabs.tabs.is_empty() && self.show_welcome_on_startup {
                    self.tabs.open_welcome();
                }

                self.watcher_needs_sync = true;
                self.search.reset_for_folder_change();
                self.startup.mark_workspace_loaded();
            }
        }
    }

    pub fn push_toast(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        description: impl Into<String>,
    ) {
        if self.settings.show_toasts {
            self.toasts.push(kind, title, description);
        }
    }

    pub fn push_agent_toast(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        description: impl Into<String>,
    ) {
        if self.settings.show_toasts && self.agent.config.show_toasts {
            self.toasts.push(kind, title, description);
        }
    }

    pub fn set_agent_error(&mut self, error: impl AsRef<str>) {
        let (title, description) = summarize_agent_error(error.as_ref());
        self.push_agent_toast(ToastKind::Error, title, description);
    }

    pub fn set_error(&mut self, error: impl ToString) {
        self.push_toast(ToastKind::Error, TOAST_TITLE_ERROR, error.to_string());
    }

    pub fn root_path(&self) -> Option<&str> {
        self.root.as_ref().map(|root| root.path.as_str())
    }

    pub fn set_sidebar_width(&mut self, width: f32) {
        let clamped = width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
        if (clamped - self.sidebar_width).abs() > 0.1 {
            self.sidebar_width = clamped;
            self.mark_session_dirty();
        }
    }

    pub fn toggle_activity_tab(&mut self, tab: ActivityTab) {
        if self.sidebar_visible && self.activity_tab == tab {
            self.sidebar_visible = false;
        } else {
            self.activity_tab = tab;
            self.sidebar_visible = true;
        }
    }

    pub fn mark_session_dirty(&mut self) {
        self.session_dirty_at = Some(Instant::now());
    }

    pub fn mark_editor_modified(&mut self) {
        if self.auto_save {
            self.auto_save_dirty_at = Some(Instant::now());
        }
        self.recompute_find_for_active();
    }

    pub fn tick_timers(&mut self, now: Instant) {
        if let Some(dirty_at) = self.session_dirty_at
            && now.duration_since(dirty_at) >= Duration::from_millis(SESSION_SAVE_DEBOUNCE_MS)
        {
            self.flush_session_now();
        }

        if self.auto_save
            && let Some(auto_at) = self.auto_save_dirty_at
            && now.duration_since(auto_at) >= Duration::from_millis(AUTO_SAVE_DEBOUNCE_MS)
        {
            self.auto_save_dirty_at = None;
            self.save_auto_saveable_tabs();
        }

        if let Some(agent_dirty_at) = self.agent_config_dirty_at
            && now.duration_since(agent_dirty_at) >= Duration::from_millis(SESSION_SAVE_DEBOUNCE_MS)
        {
            self.flush_agent_config_now();
        }

        if self.updater.should_restart(now) {
            self.updater.restart_at = None;
            self.should_exit_app = true;
        }
    }

    pub fn apply_update_event(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::Status(status) => {
                if matches!(
                    status.phase,
                    UpdatePhase::Downloading | UpdatePhase::Installing | UpdatePhase::ReadyToRestart
                ) {
                    self.startup.mark_update_check_done();
                }
                self.updater.set_status(status);
            }
            UpdateEvent::UpToDate { silent } => {
                self.startup.mark_update_check_done();
                self.updater.mark_up_to_date();
                if !silent {
                    self.push_toast(
                        ToastKind::Success,
                        UPDATE_TOAST_TITLE_UP_TO_DATE,
                        UPDATE_STATUS_UP_TO_DATE,
                    );
                }
            }
            UpdateEvent::ReadyToRestart { version } => {
                self.startup.mark_update_check_done();
                self.updater.mark_ready_to_restart(version.clone(), Instant::now());
                self.push_toast(
                    ToastKind::Success,
                    UPDATE_TOAST_TITLE_AVAILABLE,
                    format!("{UPDATE_STATUS_RESTARTING_PREFIX} {version}..."),
                );
            }
            UpdateEvent::Failed { message, silent } => {
                self.startup.mark_update_check_done();
                self.updater.mark_failed(message.clone());
                if !silent {
                    self.push_toast(ToastKind::Error, UPDATE_TOAST_TITLE_ERROR, message);
                }
            }
        }
    }

    pub fn flush_session_now(&mut self) {
        self.session_dirty_at = None;
        let session = self.to_session();
        if let Err(err) = save_workspace_session(&session) {
            self.set_error(err);
        }
    }

    pub fn to_session(&self) -> WorkspaceSession {
        let open_tabs = self
            .tabs
            .tabs
            .iter()
            .filter_map(|tab| tab.to_persisted())
            .collect();
        let active_tab_path = self
            .tabs
            .active_tab()
            .and_then(|tab| tab.file_path())
            .map(ToOwned::to_owned);

        WorkspaceSession {
            last_folder: self.root.as_ref().map(|root| root.path.clone()),
            open_tabs,
            active_tab_path,
            sidebar_width: Some(self.sidebar_width.round() as u32),
            recent_folders: self.recent_folders.clone(),
            auto_save: self.auto_save,
            show_welcome_on_startup: self.show_welcome_on_startup,
        }
    }

    pub fn open_folder(&mut self, path: &str) {
        match open_workspace_root(path) {
            Ok(root) => {
                let root_path = root.path.clone();
                let entries = root.entries.clone();
                self.explorer.clear();
                if let Err(err) = self.explorer.set_root_entries(entries) {
                    self.set_error(err);
                }
                self.root = Some(root);
                self.record_recent_folder(&root_path);
                self.search.reset_for_folder_change();
                self.externally_modified_warned.clear();
                self.watcher_error_shown = false;
                self.watcher_needs_sync = true;
                self.mark_session_dirty();
            }
            Err(err) => self.set_error(err),
        }
    }

    pub fn open_file_path(&mut self, path: &str, pin: bool) {
        match read_file_content(path) {
            Ok(content) => {
                self.tabs.open_file(path.to_owned(), content, pin);
                self.record_recent_file(path);
                self.explorer.select_single(path.to_owned());
                self.recompute_find_for_active();
                if pin {
                    self.pending_editor_focus = true;
                }
                self.mark_session_dirty();
            }
            Err(err) => self.set_error(err),
        }
    }

    pub fn create_and_open_file(&mut self, path: &str) {
        if let Err(err) = write_file_content(path, "") {
            self.set_error(err);
            return;
        }
        self.record_self_change(path);
        self.open_file_path(path, true);
        self.refresh_explorer();
    }

    pub fn record_recent_folder(&mut self, path: &str) {
        self.recent_folders.retain(|item| item != path);
        self.recent_folders.insert(0, path.to_owned());
        self.recent_folders.truncate(RECENT_FOLDERS_LIMIT);
    }

    pub fn record_recent_file(&mut self, path: &str) {
        self.recent_files.retain(|item| item != path);
        self.recent_files.insert(0, path.to_owned());
        self.recent_files.truncate(RECENT_FOLDERS_LIMIT * 2);
    }

    pub fn clear_recent_folders(&mut self) {
        self.recent_folders.clear();
        self.mark_session_dirty();
    }

    pub fn toggle_auto_save(&mut self) {
        self.auto_save = !self.auto_save;
        if self.auto_save {
            self.save_auto_saveable_tabs();
        }
        self.mark_session_dirty();
    }

    pub fn toggle_show_welcome_on_startup(&mut self) {
        self.show_welcome_on_startup = !self.show_welcome_on_startup;
        self.mark_session_dirty();
    }

    pub fn open_settings_modal(&mut self) {
        self.menus.close_menus();
        self.modal = ActiveModal::Settings {
            category: SettingsCategory::General,
        };
    }

    pub fn mark_settings_changed(&mut self, refresh_theme: bool) {
        self.settings = self.settings.clone().sanitized();
        self.settings_dirty = true;
        if refresh_theme {
            self.theme_dirty = true;
        }
    }

    pub fn flush_settings_now(&mut self) {
        if !self.settings_dirty {
            return;
        }
        self.settings_dirty = false;
        if let Err(err) = save_app_settings(&self.settings) {
            self.set_error(err);
        }
    }

    pub fn mark_agent_config_dirty(&mut self) {
        self.agent.mark_config_dirty();
        self.agent_config_dirty_at = Some(Instant::now());
    }

    pub fn flush_agent_config_now(&mut self) {
        if !self.agent.config_dirty {
            self.agent_config_dirty_at = None;
            return;
        }
        self.agent.config_dirty = false;
        self.agent_config_dirty_at = None;
        self.agent.sanitize_config();
        if let Err(err) = save_agent_config(&self.agent.config) {
            self.set_error(err);
        }
    }

    pub fn apply_agent_job_result(&mut self, result: AgentJobResult) {
        match result {
            AgentJobResult::ModelsLoaded(res) => {
                match res {
                    Ok(models) => {
                        if let Some(msg) = self.agent.finish_test_models(Ok(models)) {
                            self.push_agent_toast(
                                ToastKind::Success,
                                AGENT_TOAST_TITLE_MODELS_LOADED,
                                msg,
                            );
                        }
                        self.agent.sanitize_config();
                        self.agent_config_dirty_at = Some(Instant::now());
                    }
                    Err(err) => {
                        self.set_agent_error(&err);
                        let _ = self.agent.finish_test_models(Err(err));
                    }
                }
            }
            AgentJobResult::CompletionFinished {
                request_id,
                target,
                result,
                cooldowns,
                unavailable_models,
            } => {
                self.agent.merge_cooldowns(cooldowns);
                if self.agent.record_unavailable_models(&unavailable_models) {
                    self.agent_config_dirty_at = Some(Instant::now());
                }
                if !self.agent.is_active_request(request_id) {
                    return;
                }
                let output = match result {
                    Ok(out) => out,
                    Err(err) => {
                        self.set_agent_error(&err);
                        self.agent.fail_completion(err);
                        return;
                    }
                };

                let Some(tab_index) = self
                    .tabs
                    .tabs
                    .iter()
                    .position(|tab| tab.id == target.tab_id)
                else {
                    self.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_TAB,
                    );
                    self.agent.fail_completion(AGENT_STATUS_NO_TAB.to_owned());
                    return;
                };

                let tab = &mut self.tabs.tabs[tab_index];
                if tab.is_welcome() || tab.is_binary || tab.is_markdown_preview {
                    self.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_TAB,
                    );
                    self.agent.fail_completion(AGENT_STATUS_NO_TAB.to_owned());
                    return;
                }

                let insert_at = if tab.buffer.revision() == target.expected_revision {
                    target.insert_char.min(tab.buffer.len_chars())
                } else {
                    resolve_fallback_insert_char(&tab.buffer, tab.language)
                };
                let text = prepare_insertion_text(&tab.buffer, insert_at, &output.answer);
                let tab_id = tab.id.clone();
                if self.agent.config.typing.enabled && !text.is_empty() {
                    tab.buffer.set_tab_size(self.settings.tab_size);
                    let meta = TypingPlanMeta {
                        tab_id: tab_id.clone(),
                        model_used: output.model_used,
                        fallback_from: output.fallback_from,
                        difficulty: output.difficulty,
                    };
                    let session = TypingSession::start(
                        &mut tab.buffer,
                        insert_at,
                        &text,
                        tab.language,
                        &self.agent.config.typing,
                        self.settings.auto_close_pairs,
                        meta,
                    );
                    self.pending_scroll_to_cursor_tab = Some(tab_id);
                    self.agent.begin_typing(session);
                    return;
                }
                tab.buffer.set_cursor(insert_at, false);
                tab.buffer.insert_text(&text);
                self.pending_scroll_to_cursor_tab = Some(tab_id);
                self.mark_editor_modified();
                let msg = self.agent.finish_completion(
                    output.model_used,
                    output.fallback_from,
                    output.difficulty,
                );
                self.push_agent_toast(ToastKind::Success, AGENT_TOAST_TITLE_ANSWER_INSERTED, msg);
            }
        }
    }

    pub fn tick_agent_typing(&mut self, now: Instant) -> Option<Duration> {
        let mut session = self.agent.typing_session.take()?;
        session.set_speed_cpm(self.agent.config.typing.speed_cpm, now);
        let Some(tab_index) = self
            .tabs
            .tabs
            .iter()
            .position(|tab| tab.id == session.tab_id())
        else {
            self.agent.typing_session = Some(session);
            self.agent.cancel_typing();
            return None;
        };

        let outcome = {
            let tab = &mut self.tabs.tabs[tab_index];
            if tab.is_welcome() || tab.is_binary || tab.is_markdown_preview {
                self.agent.typing_session = Some(session);
                self.agent.cancel_typing();
                return None;
            }
            session.tick(&mut tab.buffer, now)
        };

        match outcome {
            TypingTickOutcome::Idle { next_wait } => {
                self.agent.typing_session = Some(session);
                Some(next_wait)
            }
            TypingTickOutcome::Paused => {
                self.agent.typing_session = Some(session);
                None
            }
            TypingTickOutcome::CursorRecovered { next_wait } => {
                self.pending_scroll_to_cursor_tab = Some(session.tab_id().to_owned());
                self.agent.typing_session = Some(session);
                Some(next_wait)
            }
            TypingTickOutcome::Progressed { next_wait } => {
                self.pending_scroll_to_cursor_tab = Some(session.tab_id().to_owned());
                self.agent.typing_session = Some(session);
                self.mark_editor_modified();
                Some(next_wait)
            }
            TypingTickOutcome::Completed(meta) => {
                self.mark_editor_modified();
                let msg = self.agent.finish_completion(
                    meta.model_used,
                    meta.fallback_from,
                    meta.difficulty,
                );
                self.push_agent_toast(ToastKind::Success, AGENT_TOAST_TITLE_ANSWER_INSERTED, msg);
                None
            }
            TypingTickOutcome::CancelledByUserEdit => {
                self.agent.typing_session = Some(session);
                self.agent.cancel_typing();
                None
            }
        }
    }

    pub fn toggle_pause_agent_typing(&mut self, now: Instant) -> Option<bool> {
        self.agent.toggle_pause_typing(now)
    }

    pub fn cancel_agent_activity(&mut self) -> bool {
        self.agent.cancel_active_or_typing()
    }

    pub fn clear_agent_unavailable_cache(&mut self) {
        if self.agent.clear_unavailable_cache() && self.agent.config_dirty {
            self.agent_config_dirty_at = Some(Instant::now());
        }
        self.push_agent_toast(
            ToastKind::Success,
            AGENT_TOAST_TITLE_CACHE_CLEARED,
            AGENT_STATUS_CACHE_CLEARED,
        );
    }

    pub fn reset_setting(&mut self, key: SettingKey) {
        let defaults = AppSettings::default();
        match key {
            SettingKey::AutoSave => {
                self.auto_save = false;
                self.mark_session_dirty();
            }
            SettingKey::ShowWelcomeOnStartup => {
                self.show_welcome_on_startup = true;
                self.mark_session_dirty();
            }
            SettingKey::ShowToasts => {
                self.settings.show_toasts = defaults.show_toasts;
                self.mark_settings_changed(false);
            }
            SettingKey::EditorFontSize => {
                self.settings.editor_font_size = defaults.editor_font_size;
                self.mark_settings_changed(true);
            }
            SettingKey::LineHeightFactor => {
                self.settings.line_height_factor = defaults.line_height_factor;
                self.mark_settings_changed(false);
            }
            SettingKey::TabSize => {
                self.settings.tab_size = defaults.tab_size;
                self.mark_settings_changed(false);
            }
            SettingKey::AutoClosePairs => {
                self.settings.auto_close_pairs = defaults.auto_close_pairs;
                self.mark_settings_changed(false);
            }
            SettingKey::ShowLineNumbers => {
                self.settings.show_line_numbers = defaults.show_line_numbers;
                self.mark_settings_changed(false);
            }
            SettingKey::WordWrap => {
                self.settings.word_wrap = defaults.word_wrap;
                self.mark_settings_changed(false);
            }
            SettingKey::Theme => {
                self.settings.theme = defaults.theme;
                self.mark_settings_changed(true);
            }
            SettingKey::UiFontSize => {
                self.settings.ui_font_size = defaults.ui_font_size;
                self.mark_settings_changed(true);
            }
            SettingKey::SidebarWidth => {
                self.set_sidebar_width(SIDEBAR_DEFAULT_WIDTH);
            }
        }
    }

    pub fn save_tab(&mut self, index: usize) -> Option<SaveAsRequest> {
        let tab = self.tabs.tabs.get_mut(index)?;
        if tab.is_welcome() || tab.is_binary {
            return None;
        }
        if let Some(path) = tab.file_path().map(ToOwned::to_owned) {
            let contents = tab.buffer.export_for_save();
            match write_file_content(&path, &contents) {
                Ok(()) => {
                    tab.buffer.mark_saved();
                    tab.is_preview = false;
                    self.mark_self_write(&path);
                    self.externally_modified_warned.remove(&path);
                    self.mark_session_dirty();
                }
                Err(err) => self.set_error(err),
            }
            None
        } else {
            Some(SaveAsRequest {
                tab_id: tab.id.clone(),
                initial_dir: self.root.as_ref().map(|root| root.path.clone()),
                default_name: tab.name.clone(),
            })
        }
    }

    pub fn save_active_tab(&mut self) -> Option<SaveAsRequest> {
        let idx = self.tabs.active_index?;
        self.save_tab(idx)
    }

    pub fn save_as_request_for_active(&self) -> Option<SaveAsRequest> {
        let tab = self.tabs.active_tab()?;
        if tab.is_welcome() || tab.is_binary {
            return None;
        }
        let initial_dir = tab
            .file_path()
            .map(get_parent_dir)
            .filter(|dir| !dir.is_empty())
            .or_else(|| self.root.as_ref().map(|root| root.path.clone()));
        Some(SaveAsRequest {
            tab_id: tab.id.clone(),
            initial_dir,
            default_name: tab.name.clone(),
        })
    }

    pub fn save_all_tabs(&mut self) {
        for idx in 0..self.tabs.tabs.len() {
            let has_path = self.tabs.tabs[idx].file_path().is_some();
            if has_path && self.tabs.tabs[idx].is_dirty() {
                let _ = self.save_tab(idx);
            }
        }
    }

    fn save_auto_saveable_tabs(&mut self) {
        self.save_all_tabs();
    }

    pub fn cancel_pending_save_as(&mut self, tab_id: &str) {
        if self
            .pending_close_after_save_as
            .as_ref()
            .is_some_and(|pending| pending.tab_id == tab_id)
        {
            self.pending_close_after_save_as = None;
        }
    }

    pub fn complete_save_as(&mut self, tab_id: &str, new_path: String) {
        let Some(index) = self.tabs.tabs.iter().position(|tab| tab.id == tab_id) else {
            self.cancel_pending_save_as(tab_id);
            return;
        };
        let contents = self.tabs.tabs[index].buffer.export_for_save();
        match write_file_content(&new_path, &contents) {
            Ok(()) => {
                self.mark_self_write(&new_path);
                self.externally_modified_warned.remove(&new_path);
                let final_index = self.tabs.convert_untitled_to_file(index, new_path.clone());
                self.record_recent_file(&new_path);
                self.refresh_explorer();
                self.mark_session_dirty();
                let should_close = self
                    .pending_close_after_save_as
                    .as_ref()
                    .is_some_and(|pending| pending.tab_id == tab_id);
                if should_close && let Some(pending) = self.pending_close_after_save_as.take() {
                    self.tabs.close_tab_at(final_index);
                    let remaining: Vec<usize> = pending
                        .remaining_tab_ids
                        .iter()
                        .filter_map(|id| self.tabs.tabs.iter().position(|tab| &tab.id == id))
                        .collect();
                    self.show_next_unsaved_or_continue(remaining, pending.action);
                }
                self.recompute_find_for_active();
            }
            Err(err) => {
                self.cancel_pending_save_as(tab_id);
                self.set_error(err);
            }
        }
    }

    pub fn request_close_tab(&mut self, index: usize) {
        let Some(tab) = self.tabs.tabs.get(index) else {
            return;
        };
        if !tab.is_dirty() {
            if let Some(path) = tab.file_path().map(ToOwned::to_owned) {
                self.externally_modified_warned.remove(&path);
            }
            self.tabs.close_tab_at(index);
            self.recompute_find_for_active();
            self.mark_session_dirty();
            return;
        }
        self.menus.close_menus();
        self.modal = ActiveModal::UnsavedChanges {
            tab_index: index,
            file_name: tab.name.clone(),
            remaining_tabs: Vec::new(),
            action: PendingCloseAction::CloseTab(index),
            focused_button: 0,
        };
    }

    pub fn request_close_active_tab(&mut self) {
        if let Some(active) = self.tabs.active_index {
            self.request_close_tab(active);
        }
    }

    pub fn request_close_folder(&mut self) {
        self.start_multi_close(PendingCloseAction::CloseFolder);
    }

    pub fn request_close_window(&mut self) {
        self.start_multi_close(PendingCloseAction::CloseWindow);
    }

    pub fn request_exit_app(&mut self) {
        self.start_multi_close(PendingCloseAction::ExitApp);
    }

    fn start_multi_close(&mut self, action: PendingCloseAction) {
        let dirty = self.tabs.dirty_tab_indices();
        if dirty.is_empty() {
            self.execute_pending_close(action);
            return;
        }
        let first = dirty[0];
        let remaining = dirty[1..].to_vec();
        let file_name = self.tabs.tabs[first].name.clone();
        self.menus.close_menus();
        self.tabs.active_index = Some(first);
        self.modal = ActiveModal::UnsavedChanges {
            tab_index: first,
            file_name,
            remaining_tabs: remaining,
            action,
            focused_button: 0,
        };
    }

    pub fn resolve_unsaved_modal(&mut self, choice: UnsavedChoice) -> Option<SaveAsRequest> {
        let modal_snapshot = std::mem::replace(&mut self.modal, ActiveModal::None);
        let ActiveModal::UnsavedChanges {
            tab_index,
            remaining_tabs,
            action,
            ..
        } = modal_snapshot
        else {
            return None;
        };

        match choice {
            UnsavedChoice::Cancel => None,
            UnsavedChoice::DontSave => {
                self.tabs.close_tab_at(tab_index);
                self.advance_unsaved_queue(tab_index, remaining_tabs, action);
                self.mark_session_dirty();
                None
            }
            UnsavedChoice::Save => {
                if let Some(save_as_req) = self.save_tab(tab_index) {
                    let remaining_tab_ids = remaining_tabs
                        .iter()
                        .filter_map(|&idx| self.tabs.tabs.get(idx).map(|tab| tab.id.clone()))
                        .collect();
                    self.pending_close_after_save_as = Some(PendingCloseAfterSaveAs {
                        tab_id: save_as_req.tab_id.clone(),
                        remaining_tab_ids,
                        action,
                    });
                    return Some(save_as_req);
                }
                if self
                    .tabs
                    .tabs
                    .get(tab_index)
                    .is_some_and(|tab| !tab.is_dirty())
                {
                    self.tabs.close_tab_at(tab_index);
                    self.advance_unsaved_queue(tab_index, remaining_tabs, action);
                    self.mark_session_dirty();
                }
                None
            }
        }
    }

    fn advance_unsaved_queue(
        &mut self,
        removed_index: usize,
        remaining_tabs: Vec<usize>,
        action: PendingCloseAction,
    ) {
        let adjusted: Vec<usize> = remaining_tabs
            .into_iter()
            .filter_map(|idx| {
                if idx > removed_index {
                    Some(idx - 1)
                } else if idx < removed_index {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();
        self.show_next_unsaved_or_continue(adjusted, action);
    }

    fn show_next_unsaved_or_continue(
        &mut self,
        remaining: Vec<usize>,
        action: PendingCloseAction,
    ) {
        let mut cursor = remaining.as_slice();
        while let Some((&next_idx, rest)) = cursor.split_first() {
            cursor = rest;
            if let Some(tab) = self.tabs.tabs.get(next_idx)
                && tab.is_dirty()
            {
                self.tabs.active_index = Some(next_idx);
                self.modal = ActiveModal::UnsavedChanges {
                    tab_index: next_idx,
                    file_name: tab.name.clone(),
                    remaining_tabs: rest.to_vec(),
                    action,
                    focused_button: 0,
                };
                return;
            }
        }
        self.continue_pending_close(action);
    }

    fn continue_pending_close(&mut self, action: PendingCloseAction) {
        match action {
            PendingCloseAction::CloseTab(_) => {
                self.recompute_find_for_active();
            }
            PendingCloseAction::CloseTabSet => {
                self.recompute_find_for_active();
                self.mark_session_dirty();
            }
            PendingCloseAction::CloseFolder
            | PendingCloseAction::CloseWindow
            | PendingCloseAction::ExitApp => {
                self.execute_pending_close(action);
            }
        }
    }

    fn execute_pending_close(&mut self, action: PendingCloseAction) {
        match action {
            PendingCloseAction::CloseTab(index) => {
                self.tabs.close_tab_at(index);
                self.mark_session_dirty();
            }
            PendingCloseAction::CloseTabSet => {
                self.recompute_find_for_active();
                self.mark_session_dirty();
            }
            PendingCloseAction::CloseFolder => {
                self.root = None;
                self.explorer.clear();
                self.tabs.close_all();
                self.find.close();
                self.search.reset_for_folder_change();
                self.externally_modified_warned.clear();
                self.watcher_error_shown = false;
                self.watcher_needs_sync = true;
                if self.show_welcome_on_startup {
                    self.tabs.open_welcome();
                }
                self.flush_session_now();
            }
            PendingCloseAction::CloseWindow => {
                self.flush_session_now();
                self.should_close_window = true;
            }
            PendingCloseAction::ExitApp => {
                self.flush_session_now();
                self.should_exit_app = true;
            }
        }
    }

    pub fn mark_self_write(&mut self, path: &str) {
        let now = Instant::now();
        let cutoff = Duration::from_millis(SELF_WRITE_IGNORE_MS);
        self.recent_self_writes
            .retain(|_, written_at| now.duration_since(*written_at) < cutoff);
        self.recent_self_writes.insert(path.to_owned(), now);
    }

    fn record_self_change(&mut self, path: &str) {
        self.mark_self_write(path);
        self.externally_modified_warned.remove(path);
    }

    fn is_recent_self_write(&mut self, path: &str) -> bool {
        let now = Instant::now();
        let cutoff = Duration::from_millis(SELF_WRITE_IGNORE_MS);
        self.recent_self_writes
            .retain(|_, written_at| now.duration_since(*written_at) < cutoff);
        self.recent_self_writes.contains_key(path)
    }

    pub fn apply_search_event(&mut self, event: WorkspaceSearchEvent) {
        match event {
            WorkspaceSearchEvent::QuickOpenIndexed {
                request_id,
                entries,
            } => {
                if request_id != self.search.quick_open_request_id {
                    return;
                }
                self.search.quick_open_indexing = false;
                self.search.quick_open_cancel = None;
                self.search.quick_open_filtered =
                    filter_quick_open_entries(&entries, &self.search.quick_open_query);
                self.search.quick_open_entries = entries;
                self.search.clamp_quick_open_selection();
            }
            WorkspaceSearchEvent::GlobalSearchFinished {
                request_id,
                matches,
                truncated,
            } => {
                if request_id != self.search.global_search_request_id {
                    return;
                }
                self.search.global_search_running = false;
                self.search.global_search_cancel = None;
                self.search.global_search_matches = matches;
                self.search.global_search_truncated = truncated;
                self.search.clamp_global_search_selection();
            }
        }
    }

    pub fn apply_watcher_event(&mut self, event: WatcherEvent) {
        match event {
            WatcherEvent::TreeChanged => {
                self.refresh_explorer();
            }
            WatcherEvent::FileChanged(path) => {
                if self.is_recent_self_write(&path) {
                    return;
                }
                let Some(tab_idx) = self.tabs.find_by_path(&path) else {
                    return;
                };
                let Ok(file_content) = read_file_content(&path) else {
                    return;
                };
                let is_dirty = self.tabs.tabs[tab_idx].is_dirty();
                let tab_name = self.tabs.tabs[tab_idx].name.clone();
                if is_dirty {
                    if self.externally_modified_warned.insert(path) {
                        self.push_toast(
                            ToastKind::Error,
                            WATCHER_TOAST_TITLE_MODIFIED,
                            format!("{tab_name} {WATCHER_TOAST_DESC_MODIFIED}"),
                        );
                    }
                    return;
                }
                let normalized = file_content.content.replace("\r\n", "\n");
                let disk_eol = if file_content.content.contains("\r\n") {
                    LineEnding::CrLf
                } else {
                    LineEnding::Lf
                };
                let tab = &mut self.tabs.tabs[tab_idx];
                if tab.is_binary == file_content.is_binary
                    && tab.buffer.line_ending() == disk_eol
                    && tab.buffer.text_string() == normalized
                {
                    return;
                }
                let prev_cursor = tab.buffer.cursor_char();
                tab.buffer = EditorBuffer::from_raw_text(&file_content.content);
                let clamped = prev_cursor.min(tab.buffer.len_chars());
                tab.buffer.set_cursor(clamped, false);
                tab.is_binary = file_content.is_binary;
                tab.highlight_cache = DocumentHighlightCache::default();
                tab.galley_cache.reset();
                tab.cached_text_rev = None;
                self.externally_modified_warned.remove(&path);
                if self.tabs.active_index == Some(tab_idx) {
                    self.recompute_find_for_active();
                }
            }
            WatcherEvent::FileRemoved(path) => {
                let Some(tab_idx) = self.tabs.find_by_path(&path) else {
                    return;
                };
                let is_dirty = self.tabs.tabs[tab_idx].is_dirty();
                let tab_name = self.tabs.tabs[tab_idx].name.clone();
                if is_dirty {
                    if self.externally_modified_warned.insert(path) {
                        self.push_toast(
                            ToastKind::Error,
                            WATCHER_TOAST_TITLE_REMOVED,
                            format!("{tab_name} {WATCHER_TOAST_DESC_REMOVED_DIRTY}"),
                        );
                    }
                } else {
                    self.externally_modified_warned.remove(&path);
                    self.tabs.close_tab_at(tab_idx);
                    self.recompute_find_for_active();
                    self.mark_session_dirty();
                    self.push_toast(
                        ToastKind::Error,
                        WATCHER_TOAST_TITLE_REMOVED,
                        format!("{tab_name} {WATCHER_TOAST_DESC_REMOVED_CLEAN}"),
                    );
                }
            }
            WatcherEvent::Error(message) => {
                if !self.watcher_error_shown {
                    self.watcher_error_shown = true;
                    self.push_toast(ToastKind::Error, WATCHER_TOAST_TITLE_ERROR, message);
                }
            }
        }
    }

    pub fn adjust_editor_zoom(&mut self, steps: f32) {
        let next = self.settings.editor_font_size + steps * FONT_SIZE_EDITOR_STEP;
        if (next - self.settings.editor_font_size).abs() > f32::EPSILON {
            self.settings.editor_font_size = next;
            self.mark_settings_changed(true);
            self.flush_settings_now();
        }
    }

    pub fn reset_editor_zoom(&mut self) {
        let default_size = AppSettings::default().editor_font_size;
        if (self.settings.editor_font_size - default_size).abs() > f32::EPSILON {
            self.settings.editor_font_size = default_size;
            self.mark_settings_changed(true);
            self.flush_settings_now();
        }
    }

    pub fn toggle_word_wrap(&mut self) {
        self.settings.word_wrap = !self.settings.word_wrap;
        self.mark_settings_changed(false);
        self.flush_settings_now();
    }

    pub fn toggle_tab_size(&mut self) {
        self.settings.tab_size = if self.settings.tab_size >= TAB_SIZE_LARGE {
            TAB_SIZE
        } else {
            TAB_SIZE_LARGE
        };
        self.mark_settings_changed(false);
        self.flush_settings_now();
    }

    pub fn toggle_line_ending(&mut self) {
        if let Some(tab) = self.tabs.active_tab_mut()
            && !tab.is_welcome()
            && !tab.is_binary
        {
            tab.buffer.toggle_line_ending();
            self.mark_editor_modified();
        }
    }

    pub fn open_quick_open(&mut self) {
        self.menus.close_menus();
        self.search.quick_open_query.clear();
        self.search.quick_open_selected = 0;
        self.search.quick_open_filtered =
            filter_quick_open_entries(&self.search.quick_open_entries, "");
        self.search.quick_open_needs_focus = true;
        self.modal = ActiveModal::QuickOpen;
    }

    pub fn open_global_search(&mut self) {
        self.menus.close_menus();
        self.search.global_search_needs_focus = true;
        if let Some(tab) = self.tabs.active_tab()
            && !tab.is_welcome()
            && !tab.is_binary
            && let Some(sel) = tab.buffer.selection_range()
        {
            let selected = tab
                .buffer
                .rope()
                .slice(sel.start_char..sel.end_char)
                .to_string();
            if !selected.is_empty() && !selected.contains('\n') {
                self.search.global_search_query = selected;
                self.search.global_search_dirty_at = Some(Instant::now());
            }
        }
        self.modal = ActiveModal::GlobalSearch;
    }

    pub fn open_go_to_line(&mut self) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        if tab.is_welcome() || tab.is_binary || tab.is_markdown_preview {
            return;
        }
        self.menus.close_menus();
        let (line, _) = tab.buffer.cursor_line_col();
        self.search.go_to_line_input = (line + 1).to_string();
        self.search.go_to_line_error = None;
        self.search.go_to_line_needs_focus = true;
        self.modal = ActiveModal::GoToLine;
    }

    pub fn commit_go_to_line(&mut self) -> bool {
        let Some((line_1, col_1)) = parse_line_col(&self.search.go_to_line_input) else {
            self.search.go_to_line_error = Some(GO_TO_LINE_INVALID.to_owned());
            return false;
        };
        let Some(tab) = self.tabs.active_tab_mut() else {
            self.modal = ActiveModal::None;
            return true;
        };
        if !tab.is_welcome() && !tab.is_binary && !tab.is_markdown_preview {
            tab.buffer.goto_line_col(line_1, col_1);
            self.pending_scroll_to_cursor_tab = Some(tab.id.clone());
            self.pending_editor_focus = true;
        }
        self.search.go_to_line_error = None;
        self.modal = ActiveModal::None;
        true
    }

    pub fn jump_to_file_line_col(&mut self, path: &str, line_1: usize, col_1: usize) {
        self.open_file_path(path, true);
        if let Some(tab_idx) = self.tabs.find_by_path(path) {
            let tab = &mut self.tabs.tabs[tab_idx];
            if !tab.is_binary {
                tab.is_markdown_preview = false;
                tab.buffer.goto_line_col(line_1, col_1);
                self.pending_scroll_to_cursor_tab = Some(tab.id.clone());
                self.pending_editor_focus = true;
            }
        }
    }

    pub fn switch_tab_relative(&mut self, delta: isize) {
        let len = self.tabs.tabs.len();
        if len <= 1 {
            return;
        }
        let current = self.tabs.active_index.unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(len as isize) as usize;
        self.tabs.active_index = Some(next);
        self.recompute_find_for_active();
        self.mark_session_dirty();
    }

    pub fn switch_tab_index(&mut self, zero_based_index: usize) {
        let len = self.tabs.tabs.len();
        if len == 0 {
            return;
        }
        let target = if zero_based_index >= 8 {
            len - 1
        } else if zero_based_index < len {
            zero_based_index
        } else {
            return;
        };
        self.tabs.active_index = Some(target);
        self.recompute_find_for_active();
        self.mark_session_dirty();
    }

    pub fn request_close_other_tabs(&mut self, keep_index: usize) {
        if keep_index >= self.tabs.tabs.len() {
            return;
        }
        let target_ids: Vec<String> = self
            .tabs
            .tabs
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != keep_index)
            .map(|(_, tab)| tab.id.clone())
            .collect();
        self.request_close_tab_set(target_ids);
    }

    pub fn request_close_tabs_to_right(&mut self, index: usize) {
        if index + 1 >= self.tabs.tabs.len() {
            return;
        }
        let target_ids: Vec<String> = self
            .tabs
            .tabs
            .iter()
            .skip(index + 1)
            .map(|tab| tab.id.clone())
            .collect();
        self.request_close_tab_set(target_ids);
    }

    pub fn request_close_all_tabs(&mut self) {
        let target_ids: Vec<String> = self.tabs.tabs.iter().map(|tab| tab.id.clone()).collect();
        self.request_close_tab_set(target_ids);
    }

    pub fn request_close_tab_set(&mut self, target_ids: Vec<String>) {
        if target_ids.is_empty() {
            return;
        }
        let target_set: BTreeSet<String> = target_ids.into_iter().collect();
        let mut clean_indices = Vec::new();
        for (idx, tab) in self.tabs.tabs.iter().enumerate() {
            if target_set.contains(&tab.id) && !tab.is_dirty() {
                clean_indices.push(idx);
            }
        }
        for idx in clean_indices.into_iter().rev() {
            if let Some(path) = self.tabs.tabs[idx].file_path().map(ToOwned::to_owned) {
                self.externally_modified_warned.remove(&path);
            }
            self.tabs.close_tab_at(idx);
        }

        let dirty_indices: Vec<usize> = self
            .tabs
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| target_set.contains(&tab.id) && tab.is_dirty())
            .map(|(idx, _)| idx)
            .collect();

        if dirty_indices.is_empty() {
            self.recompute_find_for_active();
            self.mark_session_dirty();
            return;
        }

        let first = dirty_indices[0];
        let remaining = dirty_indices[1..].to_vec();
        let file_name = self.tabs.tabs[first].name.clone();
        self.menus.close_menus();
        self.tabs.active_index = Some(first);
        self.modal = ActiveModal::UnsavedChanges {
            tab_index: first,
            file_name,
            remaining_tabs: remaining,
            action: PendingCloseAction::CloseTabSet,
            focused_button: 0,
        };
    }

    pub fn request_delete_entries(
        &mut self,
        target_paths: Vec<String>,
        target_name: String,
        permanent: bool,
    ) {
        if target_paths.is_empty() {
            return;
        }
        self.menus.close_menus();
        self.modal = ActiveModal::DeleteConfirm {
            target_paths,
            target_name,
            permanent,
            focused_button: 0,
        };
    }

    pub fn confirm_delete_modal(&mut self) {
        let modal_snapshot = std::mem::replace(&mut self.modal, ActiveModal::None);
        let ActiveModal::DeleteConfirm {
            target_paths,
            permanent,
            ..
        } = modal_snapshot
        else {
            return;
        };

        let normalized = ExplorerTreeState::normalize_top_level_paths(&target_paths);
        let mut deleted_any = false;
        let mut first_error = None;
        for target_path in normalized {
            match delete_entry(&target_path, permanent) {
                Ok(trashed) => {
                    if let Some(entry) = trashed {
                        self.explorer
                            .push_undo(ExplorerUndoAction::TrashDelete(entry));
                    }
                    self.record_self_change(&target_path);
                    self.tabs.remove_tabs_under_path(&target_path);
                    self.explorer.remove_from_selection_under(&target_path);
                    self.explorer.remove_from_clipboard_under(&target_path);
                    deleted_any = true;
                }
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        if deleted_any {
            self.refresh_explorer();
            self.mark_session_dirty();
        }
        if let Some(err) = first_error {
            self.set_error(err);
        }
    }

    pub fn undo_explorer_action(&mut self) {
        self.undo_explorer_action_with(|path| delete_entry(path, false));
    }

    fn undo_explorer_action_with(
        &mut self,
        remove_copy: impl Fn(&str) -> Result<Option<TrashedEntry>, AppError>,
    ) {
        let Some(action) = self.explorer.pop_undo() else {
            return;
        };
        match action {
            ExplorerUndoAction::TrashDelete(entry) => match restore_trashed_entry(&entry) {
                Ok(restored) => {
                    self.record_self_change(&restored.path);
                    self.explorer.select_single(restored.path);
                    self.refresh_explorer();
                    self.mark_session_dirty();
                }
                Err(err) => self.set_error(err),
            },
            ExplorerUndoAction::CreateCopies { created_paths } => {
                let mut removed_any = false;
                let mut first_error = None;
                for path in created_paths.into_iter().rev() {
                    match remove_copy(&path) {
                        Ok(_) => {
                            self.record_self_change(&path);
                            self.tabs.remove_tabs_under_path(&path);
                            self.explorer.remove_from_selection_under(&path);
                            self.explorer.remove_from_clipboard_under(&path);
                            removed_any = true;
                        }
                        Err(err) => {
                            if first_error.is_none() {
                                first_error = Some(err);
                            }
                        }
                    }
                }
                if removed_any {
                    self.refresh_explorer();
                    self.mark_session_dirty();
                }
                if let Some(err) = first_error {
                    self.set_error(err);
                }
            }
            ExplorerUndoAction::MoveEntries { moves } => {
                let mut restored_selection = Vec::new();
                let mut moved_any = false;
                let mut first_error = None;
                for (orig_path, dest_path) in moves.into_iter().rev() {
                    let orig_parent = get_parent_dir(&orig_path);
                    match move_entry(&dest_path, &orig_parent) {
                        Ok(restored) => {
                            self.record_self_change(&dest_path);
                            self.record_self_change(&restored.path);
                            self.tabs.rename_path(&dest_path, &restored.path);
                            restored_selection.push(restored.path);
                            moved_any = true;
                        }
                        Err(err) => {
                            if first_error.is_none() {
                                first_error = Some(err);
                            }
                        }
                    }
                }
                if moved_any {
                    self.explorer.set_selection(restored_selection);
                    self.refresh_explorer();
                    self.mark_session_dirty();
                }
                if let Some(err) = first_error {
                    self.set_error(err);
                }
            }
        }
    }

    pub fn commit_inline_input(&mut self) {
        let Some(input) = self.explorer.inline_input.take() else {
            return;
        };
        let trimmed = input.value.trim();
        if trimmed.is_empty()
            || trimmed == "."
            || trimmed == ".."
            || trimmed.contains('/')
            || trimmed.contains('\\')
            || trimmed.contains('\0')
        {
            self.set_error(ERROR_INVALID_ENTRY_NAME);
            return;
        }

        match input.mode {
            InlineInputMode::NewFile => {
                match create_file(&input.parent_dir, trimmed) {
                    Ok(created) => {
                        self.record_self_change(&created.path);
                        let _ = self.explorer.expand_path(&input.parent_dir);
                        self.refresh_explorer();
                        self.open_file_path(&created.path, true);
                    }
                    Err(err) => self.set_error(err),
                }
            }
            InlineInputMode::NewFolder => {
                match create_folder(&input.parent_dir, trimmed) {
                    Ok(created) => {
                        let _ = self.explorer.expand_path(&input.parent_dir);
                        let _ = self.explorer.expand_path(&created.path);
                        self.explorer.select_single(created.path);
                        self.refresh_explorer();
                    }
                    Err(err) => self.set_error(err),
                }
            }
            InlineInputMode::Rename => {
                let Some(old_path) = input.target_path else {
                    return;
                };
                match rename_entry(&old_path, trimmed) {
                    Ok(renamed) => {
                        self.record_self_change(&old_path);
                        self.record_self_change(&renamed.path);
                        self.tabs.rename_path(&old_path, &renamed.path);
                        self.explorer.select_single(renamed.path);
                        self.refresh_explorer();
                        self.mark_session_dirty();
                    }
                    Err(err) => self.set_error(err),
                }
            }
        }
    }

    pub fn copy_paths_to_explorer_clipboard(&mut self, paths: Vec<String>) {
        let normalized = ExplorerTreeState::normalize_top_level_paths(&paths);
        if normalized.is_empty() {
            return;
        }
        self.explorer.clipboard = Some(ExplorerClipboard {
            paths: normalized,
            mode: ExplorerClipboardMode::Copy,
        });
    }

    pub fn cut_paths_to_explorer_clipboard(&mut self, paths: Vec<String>) {
        let normalized = ExplorerTreeState::normalize_top_level_paths(&paths);
        if normalized.is_empty() {
            return;
        }
        self.explorer.clipboard = Some(ExplorerClipboard {
            paths: normalized,
            mode: ExplorerClipboardMode::Cut,
        });
    }

    pub fn move_paths_to_directory(&mut self, paths: Vec<String>, target_dir: &str) {
        let normalized = ExplorerTreeState::normalize_top_level_paths(&paths);
        if normalized.is_empty() {
            return;
        }
        let mut next_selection = Vec::new();
        let mut moved_pairs = Vec::new();
        let mut first_error = None;
        for source in normalized {
            if source == target_dir || get_parent_dir(&source) == target_dir {
                next_selection.push(source);
                continue;
            }
            match move_entry(&source, target_dir) {
                Ok(dest) => {
                    self.record_self_change(&source);
                    self.record_self_change(&dest.path);
                    self.tabs.rename_path(&source, &dest.path);
                    moved_pairs.push((source, dest.path.clone()));
                    next_selection.push(dest.path);
                }
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        if !moved_pairs.is_empty() {
            self.explorer
                .push_undo(ExplorerUndoAction::MoveEntries { moves: moved_pairs });
            let _ = self.explorer.expand_path(target_dir);
            self.explorer.set_selection(next_selection);
            self.refresh_explorer();
            self.mark_session_dirty();
        }
        if let Some(err) = first_error {
            self.set_error(err);
        }
    }

    pub fn paste_into_directory(&mut self, target_dir: &str) {
        let Some(clipboard) = self.explorer.clipboard.clone() else {
            return;
        };
        match clipboard.mode {
            ExplorerClipboardMode::Copy => {
                let normalized = ExplorerTreeState::normalize_top_level_paths(&clipboard.paths);
                let mut copied_paths = Vec::new();
                let mut first_error = None;
                for source in normalized {
                    match copy_entry(&source, target_dir) {
                        Ok(entry) => {
                            self.record_self_change(&entry.path);
                            copied_paths.push(entry.path);
                        }
                        Err(err) => {
                            if first_error.is_none() {
                                first_error = Some(err);
                            }
                        }
                    }
                }
                if !copied_paths.is_empty() {
                    self.explorer.push_undo(ExplorerUndoAction::CreateCopies {
                        created_paths: copied_paths.clone(),
                    });
                    let _ = self.explorer.expand_path(target_dir);
                    self.explorer.set_selection(copied_paths);
                    self.refresh_explorer();
                    self.mark_session_dirty();
                }
                if let Some(err) = first_error {
                    self.set_error(err);
                }
            }
            ExplorerClipboardMode::Cut => {
                self.explorer.clipboard = None;
                self.move_paths_to_directory(clipboard.paths, target_dir);
            }
        }
    }

    pub fn refresh_explorer(&mut self) {
        let root_path = self.root.as_ref().map(|root| root.path.clone());
        if let Err(err) = self.explorer.refresh_all(root_path.as_deref()) {
            self.set_error(err);
        }
    }

    pub fn collapse_explorer(&mut self) {
        self.explorer.collapse_all();
        self.mark_session_dirty();
    }

    pub fn toggle_folder(&mut self, path: &str) {
        if let Err(err) = self.explorer.toggle_expand(path) {
            self.set_error(err);
        } else {
            self.mark_session_dirty();
        }
    }

    pub fn open_find(&mut self, show_replace: bool) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        if tab.is_binary || tab.is_welcome() {
            return;
        }
        if show_replace {
            self.find.open_replace(&tab.buffer);
        } else {
            self.find.open_find(&tab.buffer);
        }
        self.pending_scroll_to_match = true;
    }

    pub fn recompute_find_for_active(&mut self) {
        if let Some(tab) = self.tabs.active_tab()
            && !tab.is_binary
            && !tab.is_welcome()
        {
            self.find.recompute(&tab.buffer);
        } else {
            self.find.matches.clear();
            self.find.active_match_index = None;
        }
    }

    pub fn step_find_next(&mut self) {
        if let Some(matched) = self.find.step_next()
            && let Some(tab) = self.tabs.active_tab_mut()
        {
            tab.buffer.select_range(matched.start_char, matched.end_char);
            self.pending_scroll_to_match = true;
        }
    }

    pub fn step_find_prev(&mut self) {
        if let Some(matched) = self.find.step_prev()
            && let Some(tab) = self.tabs.active_tab_mut()
        {
            tab.buffer.select_range(matched.start_char, matched.end_char);
            self.pending_scroll_to_match = true;
        }
    }

    pub fn replace_next_match(&mut self) {
        let Some(matched) = self.find.current_match() else {
            return;
        };
        let replace_text = self.find.replace_value.clone();
        let preserve_case = self.find.preserve_case;

        let Some(tab) = self.tabs.active_tab_mut() else {
            return;
        };
        if tab.is_welcome() || tab.is_binary {
            return;
        }

        let source_slice = tab
            .buffer
            .rope()
            .slice(matched.start_char..matched.end_char)
            .to_string();
        let replacement = if preserve_case {
            apply_preserve_case(&source_slice, &replace_text)
        } else {
            replace_text
        };

        let old_len = matched.end_char.saturating_sub(matched.start_char);
        let new_len = replacement.chars().count();
        tab.buffer
            .replace_range(matched.start_char, matched.end_char, &replacement);
        if let Some(scope) = self.find.selection_scope.as_mut() {
            scope.end_char = scope.end_char.saturating_add(new_len).saturating_sub(old_len);
        }
        self.mark_editor_modified();
        if let Some(next_match) = self.find.current_match()
            && let Some(active) = self.tabs.active_tab_mut()
        {
            active
                .buffer
                .select_range(next_match.start_char, next_match.end_char);
            self.pending_scroll_to_match = true;
        }
    }

    pub fn replace_all_matches(&mut self) {
        if self.find.matches.is_empty() {
            return;
        }
        let matches = self.find.matches.clone();
        let replace_text = self.find.replace_value.clone();
        let preserve_case = self.find.preserve_case;

        let Some(tab) = self.tabs.active_tab_mut() else {
            return;
        };
        if tab.is_welcome() || tab.is_binary {
            return;
        }

        let rope = tab.buffer.rope();
        let total_chars = rope.len_chars();
        let mut rebuilt = String::with_capacity(rope.len_bytes());
        let mut last_end = 0usize;
        let mut next_cursor = tab.buffer.cursor_char();

        for range in matches {
            if range.start_char < last_end || range.end_char > total_chars {
                continue;
            }
            for chunk in rope.slice(last_end..range.start_char).chunks() {
                rebuilt.push_str(chunk);
            }
            let slice = rope.slice(range.start_char..range.end_char).to_string();
            let replacement = if preserve_case {
                apply_preserve_case(&slice, &replace_text)
            } else {
                replace_text.clone()
            };
            rebuilt.push_str(&replacement);
            next_cursor = rebuilt.chars().count();
            last_end = range.end_char;
        }
        for chunk in rope.slice(last_end..total_chars).chunks() {
            rebuilt.push_str(chunk);
        }

        tab.buffer.replace_all_text(rebuilt, next_cursor);
        self.mark_editor_modified();
    }

    pub fn resolve_context_parent_dir(&self) -> Option<String> {
        let ctx = self.menus.context_menu.as_ref()?;
        if ctx.is_dir {
            ctx.target_path
                .clone()
                .or_else(|| self.root_path().map(ToOwned::to_owned))
        } else {
            ctx.target_path
                .as_deref()
                .map(get_parent_dir)
                .filter(|dir| !dir.is_empty())
                .or_else(|| self.root_path().map(ToOwned::to_owned))
        }
    }

    pub fn handle_rename_shortcut(&mut self) {
        let Some(selected) = self.explorer.selected_path.clone() else {
            return;
        };
        if let Some(row) = self
            .explorer
            .flattened_rows
            .iter()
            .find(|row| row.path == selected)
            .cloned()
        {
            let parent = get_parent_dir(&row.path);
            self.explorer
                .begin_inline_rename(parent, row.path, row.name, row.is_dir);
        }
    }

    pub fn handle_delete_shortcut(&mut self, permanent: bool) {
        let selected = self.explorer.effective_selection();
        if selected.is_empty() {
            return;
        }
        let target_name = if selected.len() == 1 {
            let only = &selected[0];
            self.explorer
                .flattened_rows
                .iter()
                .find(|row| &row.path == only)
                .map(|row| row.name.clone())
                .unwrap_or_else(|| crate::utils::path::get_base_name(only))
        } else {
            format!("{} {MODAL_DELETE_ITEMS_SUFFIX}", selected.len())
        };
        self.request_delete_entries(selected, target_name, permanent);
    }

    pub fn is_valid_entry_name(name: &str) -> Result<(), AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty()
            || trimmed == "."
            || trimmed == ".."
            || trimmed.contains('/')
            || trimmed.contains('\\')
            || trimmed.contains('\0')
        {
            return Err(AppError::InvalidName(name.to_owned()));
        }
        Ok(())
    }
}

pub fn parse_line_col(input: &str) -> Option<(usize, usize)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((line_part, col_part)) = trimmed.split_once(':') {
        let line = line_part.trim().parse::<usize>().ok()?;
        let col = if col_part.trim().is_empty() {
            1
        } else {
            col_part.trim().parse::<usize>().ok()?
        };
        if line == 0 || col == 0 {
            return None;
        }
        Some((line, col))
    } else {
        let line = trimmed.parse::<usize>().ok()?;
        if line == 0 {
            return None;
        }
        Some((line, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::filesystem::FileContent;

    #[test]
    fn closes_dirty_tabs_sequentially_through_modal() {
        let mut state = WorkspaceState::default();
        let idx = state.tabs.open_untitled();
        state.tabs.tabs[idx].buffer.insert_text("unsaved");
        state.request_close_tab(idx);
        assert!(matches!(state.modal, ActiveModal::UnsavedChanges { .. }));

        state.resolve_unsaved_modal(UnsavedChoice::DontSave);
        assert!(!state.modal.is_open());
        assert!(state.tabs.tabs.is_empty());
    }

    #[test]
    fn replaces_matches_with_preserve_case() {
        let mut state = WorkspaceState::default();
        let file = FileContent {
            path: "/test.js".to_owned(),
            content: "let Foo = 1;\nlet foo = 2;".to_owned(),
            is_binary: false,
        };
        state.tabs.open_file("/test.js".to_owned(), file, true);
        state.open_find(true);
        state.find.query = "foo".to_owned();
        state.find.replace_value = "bar".to_owned();
        state.find.preserve_case = true;
        state.recompute_find_for_active();
        assert_eq!(state.find.matches.len(), 2);

        state.replace_all_matches();
        assert_eq!(
            state.tabs.active_tab().map(|tab| tab.buffer.text_string()),
            Some("let Bar = 1;\nlet bar = 2;".to_owned())
        );
    }

    #[test]
    fn cancelling_save_as_aborts_pending_close_queue() {
        let mut state = WorkspaceState::default();
        let first = state.tabs.open_untitled();
        let second = state.tabs.open_untitled();
        state.tabs.tabs[first].buffer.insert_text("one");
        state.tabs.tabs[second].buffer.insert_text("two");
        let first_id = state.tabs.tabs[first].id.clone();

        state.request_close_window();
        assert!(matches!(state.modal, ActiveModal::UnsavedChanges { .. }));

        state.resolve_unsaved_modal(UnsavedChoice::Save);
        assert!(state.pending_close_after_save_as.is_some());
        state.cancel_pending_save_as(&first_id);
        assert!(state.pending_close_after_save_as.is_none());
        assert_eq!(state.tabs.tabs.len(), 2);
    }

    #[test]
    fn cancelling_generation_sets_flag_and_ignores_stale_completion() {
        use std::sync::atomic::Ordering;
        use crate::models::agent::{AgentCompletionOutput, AgentCompletionTarget, TaskDifficulty};

        let mut state = WorkspaceState::default();
        let file = FileContent {
            path: "/test.js".to_owned(),
            content: "let x = 1;".to_owned(),
            is_binary: false,
        };
        let idx = state.tabs.open_file("/test.js".to_owned(), file, true);
        let tab_id = state.tabs.tabs[idx].id.clone();
        let expected_revision = state.tabs.tabs[idx].buffer.revision();

        let (request_id, cancel_flag) = state.agent.begin_completion();
        assert!(!cancel_flag.load(Ordering::Acquire));
        assert!(state.cancel_agent_activity());
        assert!(cancel_flag.load(Ordering::Acquire));
        assert!(!state.agent.is_running);

        state.apply_agent_job_result(AgentJobResult::CompletionFinished {
            request_id,
            target: AgentCompletionTarget {
                tab_id,
                insert_char: 0,
                expected_revision,
            },
            result: Ok(AgentCompletionOutput {
                answer: "let y = 2;".to_owned(),
                model_used: "m".to_owned(),
                fallback_from: None,
                difficulty: TaskDifficulty::Simple,
            }),
            cooldowns: std::collections::HashMap::new(),
            unavailable_models: Vec::new(),
        });

        assert_eq!(
            state.tabs.tabs[idx].buffer.text_string(),
            "let x = 1;"
        );
        assert!(!state.agent.is_typing());
    }

    #[test]
    fn agent_scroll_tracks_progress_and_recovery_and_rejects_markdown_preview() {
        use crate::models::agent::{AgentCompletionOutput, AgentCompletionTarget, TaskDifficulty};

        let mut state = WorkspaceState::default();
        let md_file = FileContent {
            path: "/readme.md".to_owned(),
            content: "# Title".to_owned(),
            is_binary: false,
        };
        let md_idx = state.tabs.open_file("/readme.md".to_owned(), md_file, true);
        state.tabs.tabs[md_idx].is_markdown_preview = true;
        let md_id = state.tabs.tabs[md_idx].id.clone();
        let md_rev = state.tabs.tabs[md_idx].buffer.revision();

        let (req_id, _flag) = state.agent.begin_completion();
        state.apply_agent_job_result(AgentJobResult::CompletionFinished {
            request_id: req_id,
            target: AgentCompletionTarget {
                tab_id: md_id,
                insert_char: 0,
                expected_revision: md_rev,
            },
            result: Ok(AgentCompletionOutput {
                answer: "blocked".to_owned(),
                model_used: "m".to_owned(),
                fallback_from: None,
                difficulty: TaskDifficulty::Simple,
            }),
            cooldowns: std::collections::HashMap::new(),
            unavailable_models: Vec::new(),
        });
        assert_eq!(state.tabs.tabs[md_idx].buffer.text_string(), "# Title");
        assert!(!state.agent.is_typing());
        assert!(state.pending_scroll_to_cursor_tab.is_none());

        let js_file = FileContent {
            path: "/script.js".to_owned(),
            content: String::new(),
            is_binary: false,
        };
        let js_idx = state.tabs.open_file("/script.js".to_owned(), js_file, true);
        let js_id = state.tabs.tabs[js_idx].id.clone();
        let js_rev = state.tabs.tabs[js_idx].buffer.revision();
        state.agent.config.typing.enabled = true;
        state.agent.config.typing.allow_typos = false;
        state.agent.config.typing.arrow_corrections = false;

        let (req_id, _flag) = state.agent.begin_completion();
        state.apply_agent_job_result(AgentJobResult::CompletionFinished {
            request_id: req_id,
            target: AgentCompletionTarget {
                tab_id: js_id.clone(),
                insert_char: 0,
                expected_revision: js_rev,
            },
            result: Ok(AgentCompletionOutput {
                answer: "const value = 42;".to_owned(),
                model_used: "m".to_owned(),
                fallback_from: None,
                difficulty: TaskDifficulty::Simple,
            }),
            cooldowns: std::collections::HashMap::new(),
            unavailable_models: Vec::new(),
        });
        assert_eq!(state.pending_scroll_to_cursor_tab.as_deref(), Some(js_id.as_str()));

        state.pending_scroll_to_cursor_tab = None;
        let now = Instant::now();
        let wait = state.tick_agent_typing(now);
        assert!(wait.is_some());
        assert_eq!(state.pending_scroll_to_cursor_tab.as_deref(), Some(js_id.as_str()));

        state.pending_scroll_to_cursor_tab = None;
        let idle_wait = state.tick_agent_typing(now);
        assert!(idle_wait.is_some());
        assert!(state.pending_scroll_to_cursor_tab.is_none());

        state.tabs.tabs[js_idx].buffer.set_cursor(0, false);
        let recovery_wait = state.tick_agent_typing(now + Duration::from_secs(5));
        assert!(recovery_wait.is_some());
        assert_eq!(state.pending_scroll_to_cursor_tab.as_deref(), Some(js_id.as_str()));
    }

    #[test]
    fn explorer_multi_copy_cut_paste_and_move_work_end_to_end() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root_dir = std::env::temp_dir().join(format!("codify_explorer_multi_{nanos}"));
        let dest_dir = root_dir.join("dest");
        assert!(fs::create_dir_all(&dest_dir).is_ok());

        let file_a = root_dir.join("cos.js");
        let file_b = root_dir.join("other.js");
        assert!(fs::write(&file_a, "let a = 1;").is_ok());
        assert!(fs::write(&file_b, "let b = 2;").is_ok());

        let root_str = root_dir.to_string_lossy().into_owned();
        let dest_str = dest_dir.to_string_lossy().into_owned();
        let file_a_str = file_a.to_string_lossy().into_owned();
        let file_b_str = file_b.to_string_lossy().into_owned();

        let mut state = WorkspaceState::default();
        state.open_folder(&root_str);
        state.open_file_path(&file_a_str, true);

        state.copy_paths_to_explorer_clipboard(vec![file_a_str.clone()]);
        state.paste_into_directory(&root_str);
        assert!(root_dir.join("cos copy.js").is_file());
        state.paste_into_directory(&root_str);
        assert!(root_dir.join("cos copy 2.js").is_file());
        state.undo_explorer_action_with(|path| delete_entry(path, true));
        assert!(!root_dir.join("cos copy 2.js").exists());
        assert!(!state.toasts.has_active());

        state.cut_paths_to_explorer_clipboard(vec![file_a_str.clone(), file_b_str.clone()]);
        assert!(state.explorer.is_cut_path(&file_a_str));
        assert!(state.explorer.is_cut_path(&file_b_str));

        state.move_paths_to_directory(vec![file_a_str.clone()], &root_str);
        assert!(file_a.is_file());
        assert!(!state.toasts.has_active());

        state.paste_into_directory(&dest_str);
        assert!(state.explorer.clipboard.is_none());
        assert!(!file_a.exists());
        assert!(!file_b.exists());
        let moved_a = dest_dir.join("cos.js");
        let moved_b = dest_dir.join("other.js");
        assert!(moved_a.is_file());
        assert!(moved_b.is_file());
        assert!(state.explorer.is_selected(&moved_a.to_string_lossy()));
        assert!(state.explorer.is_selected(&moved_b.to_string_lossy()));
        assert!(
            state
                .tabs
                .tabs
                .iter()
                .any(|tab| tab.id == moved_a.to_string_lossy())
        );

        state.undo_explorer_action();
        assert!(file_a.is_file());
        assert!(file_b.is_file());
        assert!(!moved_a.exists());
        assert!(!moved_b.exists());
        assert!(state.tabs.tabs.iter().any(|tab| tab.id == file_a_str));

        let _ = fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn creating_new_file_marks_self_write_and_suppresses_watcher_toast() {
        use crate::models::explorer::InlineInputState;
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root_dir = std::env::temp_dir().join(format!("codify_new_file_watch_{nanos}"));
        assert!(fs::create_dir_all(&root_dir).is_ok());

        let root_str = root_dir.to_string_lossy().into_owned();
        let created_path = root_dir.join("javascript.js");
        let created_str = created_path.to_string_lossy().into_owned();

        let mut state = WorkspaceState::default();
        state.open_folder(&root_str);
        state.externally_modified_warned.insert(created_str.clone());
        state.explorer.inline_input = Some(InlineInputState {
            mode: InlineInputMode::NewFile,
            parent_dir: root_str,
            target_path: None,
            value: "javascript.js".to_owned(),
            focus_requested: false,
            select_stem: false,
            is_dir: false,
        });
        state.commit_inline_input();

        assert!(created_path.is_file());
        assert!(!state.externally_modified_warned.contains(&created_str));
        if let Some(idx) = state.tabs.find_by_path(&created_str) {
            state.tabs.tabs[idx].buffer.insert_text("console.log(1);");
        }
        state.apply_watcher_event(WatcherEvent::FileChanged(created_str.clone()));
        assert!(!state.externally_modified_warned.contains(&created_str));
        assert!(!state.toasts.has_active());

        let _ = fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn parse_line_col_validates_and_defaults_column() {
        assert_eq!(parse_line_col("12"), Some((12, 1)));
        assert_eq!(parse_line_col(" 12 : 4 "), Some((12, 4)));
        assert_eq!(parse_line_col("7:"), Some((7, 1)));
        assert_eq!(parse_line_col(""), None);
        assert_eq!(parse_line_col("0"), None);
        assert_eq!(parse_line_col("3:0"), None);
        assert_eq!(parse_line_col("abc"), None);
    }

    #[test]
    fn editor_zoom_sanitizes_to_min_and_max_bounds() {
        use crate::constants::editor::{FONT_SIZE_EDITOR_MAX, FONT_SIZE_EDITOR_MIN};

        let too_small = AppSettings {
            editor_font_size: 1.0,
            ..AppSettings::default()
        }
        .sanitized();
        assert_eq!(too_small.editor_font_size, FONT_SIZE_EDITOR_MIN);

        let too_large = AppSettings {
            editor_font_size: 999.0,
            ..AppSettings::default()
        }
        .sanitized();
        assert_eq!(too_large.editor_font_size, FONT_SIZE_EDITOR_MAX);
    }

    #[test]
    fn tab_switching_and_batch_close_respect_dirty_tabs() {
        let mut state = WorkspaceState::default();
        let t0 = state.tabs.open_untitled();
        let t1 = state.tabs.open_untitled();
        let t2 = state.tabs.open_untitled();
        state.tabs.tabs[t1].buffer.insert_text("dirty");
        state.tabs.active_index = Some(t0);

        state.switch_tab_relative(-1);
        assert_eq!(state.tabs.active_index, Some(t2));
        state.switch_tab_relative(1);
        assert_eq!(state.tabs.active_index, Some(t0));
        state.switch_tab_index(8);
        assert_eq!(state.tabs.active_index, Some(t2));
        state.switch_tab_index(1);
        assert_eq!(state.tabs.active_index, Some(t1));

        state.request_close_tabs_to_right(t1);
        assert_eq!(state.tabs.tabs.len(), 2);

        state.request_close_other_tabs(t0);
        assert!(matches!(state.modal, ActiveModal::UnsavedChanges { .. }));
        state.resolve_unsaved_modal(UnsavedChoice::Cancel);
        assert_eq!(state.tabs.tabs.len(), 2);

        state.request_close_all_tabs();
        assert_eq!(state.tabs.tabs.len(), 1);
        assert!(matches!(state.modal, ActiveModal::UnsavedChanges { .. }));
        state.resolve_unsaved_modal(UnsavedChoice::DontSave);
        assert!(state.tabs.tabs.is_empty());
    }

    #[test]
    fn watcher_events_handle_self_write_reload_dirty_removed_and_errors() {
        use std::fs;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root_dir = std::env::temp_dir().join(format!("codify_watcher_{nanos}"));
        assert!(fs::create_dir_all(&root_dir).is_ok());

        let clean_path = root_dir.join("clean.txt");
        let dirty_path = root_dir.join("dirty.txt");
        assert!(fs::write(&clean_path, "initial long content").is_ok());
        assert!(fs::write(&dirty_path, "base").is_ok());

        let clean_str = clean_path.to_string_lossy().into_owned();
        let dirty_str = dirty_path.to_string_lossy().into_owned();

        let mut state = WorkspaceState::default();
        state.open_file_path(&clean_str, true);
        if let Some(idx) = state.tabs.find_by_path(&clean_str) {
            state.tabs.tabs[idx].buffer.set_cursor(18, false);
        }

        state.recent_self_writes.insert(clean_str.clone(), Instant::now());
        assert!(fs::write(&clean_path, "short").is_ok());
        state.apply_watcher_event(WatcherEvent::FileChanged(clean_str.clone()));
        assert_eq!(
            state.tabs.find_by_path(&clean_str).map(|i| state.tabs.tabs[i].buffer.text_string()),
            Some("initial long content".to_owned())
        );

        state.recent_self_writes.clear();
        state.apply_watcher_event(WatcherEvent::FileChanged(clean_str.clone()));
        let clean_idx = state.tabs.find_by_path(&clean_str);
        assert_eq!(
            clean_idx.map(|i| state.tabs.tabs[i].buffer.text_string()),
            Some("short".to_owned())
        );
        assert_eq!(
            clean_idx.map(|i| state.tabs.tabs[i].buffer.cursor_char()),
            Some(5)
        );

        state.open_file_path(&dirty_str, true);
        if let Some(idx) = state.tabs.find_by_path(&dirty_str) {
            state.tabs.tabs[idx].buffer.insert_text("!");
        }
        assert!(fs::write(&dirty_path, "external").is_ok());
        state.apply_watcher_event(WatcherEvent::FileChanged(dirty_str.clone()));
        assert_eq!(
            state.tabs.find_by_path(&dirty_str).map(|i| state.tabs.tabs[i].buffer.text_string()),
            Some("!base".to_owned())
        );
        assert!(state.externally_modified_warned.contains(&dirty_str));

        state.apply_watcher_event(WatcherEvent::FileRemoved(dirty_str.clone()));
        assert!(state.tabs.find_by_path(&dirty_str).is_some());

        state.apply_watcher_event(WatcherEvent::FileRemoved(clean_str.clone()));
        assert!(state.tabs.find_by_path(&clean_str).is_none());

        state.apply_watcher_event(WatcherEvent::Error("boom".to_owned()));
        assert!(state.watcher_error_shown);
        state.apply_watcher_event(WatcherEvent::Error("boom2".to_owned()));
        assert!(state.watcher_error_shown);

        let _ = fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn startup_event_restores_session_and_activates_launch_file() {
        use crate::models::filesystem::FileContent;
        use crate::models::startup::{StartupTabData, StartupWorkspaceData};

        let mut state = WorkspaceState::default();
        let root = WorkspaceRoot {
            path: "/workspace".to_owned(),
            name: "workspace".to_owned(),
            entries: Vec::new(),
        };
        let session = WorkspaceSession {
            last_folder: Some("/workspace".to_owned()),
            active_tab_path: Some("/workspace/session.rs".to_owned()),
            show_welcome_on_startup: true,
            ..WorkspaceSession::default()
        };
        let workspace = StartupWorkspaceData {
            root: Some(root),
            open_tabs: vec![StartupTabData {
                path: "/workspace/session.rs".to_owned(),
                content: FileContent {
                    path: "/workspace/session.rs".to_owned(),
                    content: "fn old() {}".to_owned(),
                    is_binary: false,
                },
                is_pinned: false,
            }],
            launch_tabs: vec![StartupTabData {
                path: "/outside/opened.rs".to_owned(),
                content: FileContent {
                    path: "/outside/opened.rs".to_owned(),
                    content: "fn launched() {}".to_owned(),
                    is_binary: false,
                },
                is_pinned: true,
            }],
            active_launch_path: Some("/outside/opened.rs".to_owned()),
        };

        state.apply_startup_event(StartupEvent::SessionAndWorkspaceLoaded { session, workspace });

        assert_eq!(state.root_path(), Some("/workspace"));
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(
            state.tabs.active_tab().and_then(|tab| tab.file_path()),
            Some("/outside/opened.rs")
        );
        assert!(state.tabs.active_tab().is_some_and(|tab| !tab.is_preview));
        assert!(state.session_dirty_at.is_some());
    }

    #[test]
    fn startup_event_pins_existing_session_tab_when_launched() {
        use crate::models::filesystem::FileContent;
        use crate::models::startup::{StartupTabData, StartupWorkspaceData};

        let mut state = WorkspaceState::default();
        let root = WorkspaceRoot {
            path: "/workspace".to_owned(),
            name: "workspace".to_owned(),
            entries: Vec::new(),
        };
        let session = WorkspaceSession {
            last_folder: Some("/workspace".to_owned()),
            active_tab_path: Some("/workspace/other.rs".to_owned()),
            ..WorkspaceSession::default()
        };
        let workspace = StartupWorkspaceData {
            root: Some(root),
            open_tabs: vec![
                StartupTabData {
                    path: "/workspace/target.rs".to_owned(),
                    content: FileContent {
                        path: "/workspace/target.rs".to_owned(),
                        content: "fn target() {}".to_owned(),
                        is_binary: false,
                    },
                    is_pinned: false,
                },
                StartupTabData {
                    path: "/workspace/other.rs".to_owned(),
                    content: FileContent {
                        path: "/workspace/other.rs".to_owned(),
                        content: "fn other() {}".to_owned(),
                        is_binary: false,
                    },
                    is_pinned: true,
                },
            ],
            launch_tabs: Vec::new(),
            active_launch_path: Some("/workspace/target.rs".to_owned()),
        };

        state.apply_startup_event(StartupEvent::SessionAndWorkspaceLoaded { session, workspace });

        assert_eq!(state.root_path(), Some("/workspace"));
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(
            state.tabs.active_tab().and_then(|tab| tab.file_path()),
            Some("/workspace/target.rs")
        );
        assert!(state.tabs.active_tab().is_some_and(|tab| !tab.is_preview));
    }
}
