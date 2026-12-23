use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::app::background::{
    AgentCompletionRequest, BackgroundTasks, spawn_agent_completion, spawn_agent_test_models,
    spawn_startup_load, spawn_update_check,
};
use crate::app::keyboard::{dispatch_global_shortcuts, route_clipboard_shortcuts};
use crate::constants::animation::{FADE_DURATION_SEC, TOAST_SLIDE_DURATION_SEC};
use crate::constants::filesystem::SEARCH_DEBOUNCE_MS;
use crate::constants::layout::{AUTO_SAVE_DEBOUNCE_MS, SESSION_SAVE_DEBOUNCE_MS};
use crate::constants::updater::UPDATE_REPAINT_INTERVAL_MS;
use crate::editor::agent_context::{extract_nearby_question, resolve_agent_insert_char};
use crate::editor::galley_cache::FontAtlasTracker;
use crate::editor::highlighter::SyntaxHighlighter;
use crate::editor::markdown::MarkdownPreviewEngine;
use crate::editor::pairs;
use crate::error::AppError;
use crate::i18n::en::{
    AGENT_STATUS_NO_MODEL, AGENT_STATUS_NO_QUESTION, AGENT_STATUS_NO_TAB, AGENT_STATUS_NO_URL,
    AGENT_TOAST_TITLE_NOTICE,
};
use crate::models::agent::{AgentCompletionTarget, AgentModelMode, AgentStatusKind};
use crate::models::explorer::ActivityTab;
use crate::models::toast::ToastKind;
use crate::models::updater::UpdatePhase;
use crate::services::clipboard::{read_clipboard_text, write_clipboard_text};
use crate::services::dialogs::{
    spawn_create_file_dialog, spawn_open_file_dialog, spawn_open_folder_dialog,
    spawn_save_as_dialog,
};
use crate::services::file_ops::{open_external_url, reveal_in_file_manager};
use crate::services::watcher::WorkspaceWatcher;
use crate::services::window::{
    ExitSignalWatcher, broadcast_exit_signal, collect_launch_file_paths, launched_as_fresh_window,
    spawn_new_window,
};
use crate::services::workspace_search::{spawn_global_search, spawn_quick_open_index};
use crate::state::startup::StartupState;
use crate::state::updater::UpdaterState;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::ui::agent::sidebar::show_agent_sidebar;
use crate::ui::editor::workspace::show_editor_workspace;
use crate::ui::explorer::sidebar::show_explorer_sidebar;
use crate::ui::icons::register_image_loaders;
use crate::ui::layout::activity_bar::show_activity_bar;
use crate::ui::layout::sidebar_resizer::show_sidebar_resizer;
use crate::ui::layout::splash::show_splash_overlay;
use crate::ui::layout::title_bar::{apply_pending_pointer_release, show_title_bar};
use crate::ui::layout::toasts::show_toasts;
use crate::ui::layout::window_resizer::show_window_resizer;
use crate::ui::menus::editor_context_menu::show_editor_context_menu;
use crate::ui::menus::explorer_context_menu::show_explorer_context_menu;
use crate::ui::menus::file_menu::show_file_menu;
use crate::ui::menus::tab_context_menu::show_tab_context_menu;
use crate::ui::modals::show_active_modal;
use crate::ui::theme::colors::palette;
use crate::ui::theme::style::{apply_theme, configure_fonts, window_corner_radius};
use crate::utils::path::to_relative_path;
use egui::CornerRadius;

pub struct CodifyApp {
    state: WorkspaceState,
    highlighter: SyntaxHighlighter,
    markdown: MarkdownPreviewEngine,
    font_atlas_tracker: FontAtlasTracker,
    background: BackgroundTasks,
    exit_watcher: ExitSignalWatcher,
    watcher: WorkspaceWatcher,
}

impl CodifyApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        register_image_loaders(&cc.egui_ctx);
        configure_fonts(&cc.egui_ctx);
        cc.egui_ctx.options_mut(|opts| {
            opts.zoom_with_keyboard = false;
        });

        let fresh_window = launched_as_fresh_window();
        let launch_paths = collect_launch_file_paths();
        let check_updates_on_startup = cfg!(not(debug_assertions));
        let mut updater = UpdaterState::default();
        if check_updates_on_startup {
            updater.begin_check();
        }
        let state = WorkspaceState {
            startup: StartupState::new(check_updates_on_startup),
            updater,
            ..WorkspaceState::default()
        };
        apply_theme(
            &cc.egui_ctx,
            state.settings.theme,
            state.settings.ui_font_size,
            state.settings.editor_font_size,
        );
        let exit_watcher = ExitSignalWatcher::start(cc.egui_ctx.clone());
        let background = BackgroundTasks::new();
        spawn_startup_load(
            background.startup_sender(),
            cc.egui_ctx.clone(),
            fresh_window,
            launch_paths,
        );
        if check_updates_on_startup {
            spawn_update_check(background.updater_sender(), cc.egui_ctx.clone(), true);
        }

        Self {
            state,
            highlighter: SyntaxHighlighter::new(),
            markdown: MarkdownPreviewEngine::default(),
            font_atlas_tracker: FontAtlasTracker::default(),
            background,
            exit_watcher,
            watcher: WorkspaceWatcher::new(),
        }
    }
}

impl eframe::App for CodifyApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let fallback_pos = ctx
            .input(|input| input.pointer.latest_pos())
            .unwrap_or(egui::Pos2::ZERO);
        apply_pending_pointer_release(
            raw_input,
            &mut self.state.pending_pointer_release,
            fallback_pos,
        );
        route_clipboard_shortcuts(ctx, raw_input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.state.font_atlas_epoch = self.font_atlas_tracker.observe(&ctx);

        if ctx.input(|i| i.viewport().close_requested())
            && !self.state.should_close_window
            && !self.state.should_exit_app
            && (self.state.tabs.has_dirty_tabs() || self.state.modal.is_open())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.state.request_close_window();
        }

        if self.background.poll(&mut self.state) {
            ctx.request_repaint();
        }
        if self.state.watcher_needs_sync {
            self.state.watcher_needs_sync = false;
            self.state.watcher_error_shown = false;
            self.watcher.watch(
                self.state.root_path(),
                self.background.watcher_sender(),
                ctx.clone(),
            );
        }
        if self.exit_watcher.take_external_exit_request() {
            self.state.request_close_window();
        }
        self.state.is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

        if self.state.theme_dirty {
            self.state.theme_dirty = false;
            apply_theme(
                &ctx,
                self.state.settings.theme,
                self.state.settings.ui_font_size,
                self.state.settings.editor_font_size,
            );
        }
        self.state.flush_settings_now();

        self.state.tick_timers(Instant::now());
        if self.state.session_dirty_at.is_some()
            || self.state.auto_save_dirty_at.is_some()
            || self.state.agent_config_dirty_at.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(
                SESSION_SAVE_DEBOUNCE_MS.min(AUTO_SAVE_DEBOUNCE_MS),
            ));
        }
        let frame_dt = ctx.input(|i| i.stable_dt);
        if self.state.toasts.tick(frame_dt) {
            ctx.request_repaint();
        }
        if self.state.agent.is_testing || self.state.agent.is_running {
            ctx.request_repaint();
        }
        if self.state.updater.is_busy || self.state.updater.restart_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(UPDATE_REPAINT_INTERVAL_MS));
        }
        if let Some(wait) = self.state.tick_agent_typing(Instant::now()) {
            ctx.request_repaint_after(wait);
        }

        let show_update_splash = matches!(
            self.state.updater.status.phase,
            UpdatePhase::Downloading | UpdatePhase::Installing | UpdatePhase::ReadyToRestart
        );
        let splash_active = self.state.startup.is_loading() || show_update_splash;

        let mut actions = Vec::new();
        if !splash_active {
            dispatch_global_shortcuts(&ctx, &mut self.state, &mut actions);
        }

        let window_radius = CornerRadius::same(window_corner_radius(self.state.is_maximized));
        ui.painter()
            .rect_filled(ctx.content_rect(), window_radius, palette().bg_app);

        show_title_bar(ui, &mut self.state, &mut actions);
        let activity_bar_rect = show_activity_bar(ui, &mut self.state);
        let slide_t = ctx.animate_bool_with_time(
            egui::Id::unique("codify_sidebar_slide"),
            self.state.sidebar_visible,
            TOAST_SLIDE_DURATION_SEC,
        );
        let eased_slide = 1.0 - (1.0 - slide_t).powi(3);
        let sidebar_visual_width = if slide_t >= 1.0 {
            self.state.sidebar_width
        } else {
            (self.state.sidebar_width * eased_slide).round()
        };
        let sidebar_rect = if slide_t > 0.0 && sidebar_visual_width > 0.0 {
            Some(match self.state.activity_tab {
                ActivityTab::Explorer => {
                    show_explorer_sidebar(ui, &mut self.state, sidebar_visual_width, &mut actions)
                }
                ActivityTab::Agent => {
                    show_agent_sidebar(ui, &mut self.state, sidebar_visual_width, &mut actions)
                }
            })
        } else {
            None
        };
        show_editor_workspace(
            ui,
            &mut self.state,
            &self.highlighter,
            &mut self.markdown,
            &mut actions,
        );
        if let Some(rect) = sidebar_rect {
            let can_resize = self.state.sidebar_visible && slide_t >= 1.0;
            show_sidebar_resizer(
                &ctx,
                activity_bar_rect.right(),
                rect.right(),
                rect.top(),
                rect.bottom(),
                can_resize,
                &mut self.state,
            );
        }
        show_file_menu(&ctx, &mut self.state, &mut actions);
        show_explorer_context_menu(&ctx, &mut self.state, &mut actions);
        show_editor_context_menu(&ctx, &mut self.state, &mut actions);
        show_tab_context_menu(&ctx, &mut self.state, &mut actions);
        show_active_modal(&ctx, &mut self.state, &mut actions);
        if let Some(dirty_at) = self.state.search.global_search_dirty_at {
            let elapsed = dirty_at.elapsed();
            let debounce = Duration::from_millis(SEARCH_DEBOUNCE_MS);
            if elapsed >= debounce {
                self.state.search.global_search_dirty_at = None;
                let query = self.state.search.global_search_query.trim().to_owned();
                if query.is_empty() {
                    self.state.search.cancel_global_search();
                    self.state.search.global_search_matches.clear();
                    self.state.search.global_search_truncated = false;
                    self.state.search.global_search_selected = 0;
                } else if let Some(root) = self.state.root_path().map(ToOwned::to_owned) {
                    let case_sensitive = self.state.search.global_search_case_sensitive;
                    let (req_id, cancel_flag) = self.state.search.next_global_search_request();
                    spawn_global_search(
                        self.background.search_sender(),
                        ctx.clone(),
                        root,
                        query,
                        case_sensitive,
                        req_id,
                        cancel_flag,
                    );
                }
            } else {
                ctx.request_repaint_after(debounce - elapsed);
            }
        }
        if self.state.search.quick_open_indexing || self.state.search.global_search_running {
            ctx.request_repaint();
        }
        show_window_resizer(&ctx, &self.state, &mut actions);
        show_toasts(&ctx, &mut self.state);

        let splash_opacity = ctx.animate_bool_with_time(
            egui::Id::unique("codify_splash_opacity"),
            splash_active,
            FADE_DURATION_SEC,
        );
        if splash_opacity > 0.0 {
            show_splash_overlay(
                &ctx,
                &self.state.startup,
                &self.state.updater.status,
                self.state.is_maximized,
                splash_opacity,
            );
        }
        if splash_active || splash_opacity > 0.0 {
            ctx.request_repaint();
        }

        execute_actions(&ctx, &mut self.state, &self.background, actions);
        if self.state.toasts.has_active() && self.state.settings.show_toasts {
            ctx.request_repaint();
        }

        if self.state.should_exit_app {
            let _ = broadcast_exit_signal();
            self.watcher.stop();
            self.exit_watcher.stop();
            self.state.flush_session_now();
            self.state.flush_settings_now();
            self.state.flush_agent_config_now();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if self.state.should_close_window {
            self.watcher.stop();
            self.exit_watcher.stop();
            self.state.flush_session_now();
            self.state.flush_settings_now();
            self.state.flush_agent_config_now();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn on_exit(&mut self) {
        self.watcher.stop();
        self.exit_watcher.stop();
        self.state.flush_session_now();
        self.state.flush_settings_now();
        self.state.flush_agent_config_now();
    }
}

fn execute_actions(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    background: &BackgroundTasks,
    actions: Vec<UiAction>,
) {
    for action in actions {
        match action {
            UiAction::NewTextFile => {
                state.tabs.open_untitled();
                state.pending_editor_focus = true;
                state.recompute_find_for_active();
                state.mark_session_dirty();
            }
            UiAction::RequestCreateNewFile => {
                spawn_create_file_dialog(
                    background.dialog_sender(),
                    ctx.clone(),
                    state.root_path().map(ToOwned::to_owned),
                );
            }
            UiAction::NewWindow => {
                if let Err(err) = spawn_new_window() {
                    state.set_error(err);
                }
            }
            UiAction::RequestOpenFile => {
                spawn_open_file_dialog(
                    background.dialog_sender(),
                    ctx.clone(),
                    state.root_path().map(ToOwned::to_owned),
                );
            }
            UiAction::RequestOpenFolder => {
                spawn_open_folder_dialog(
                    background.dialog_sender(),
                    ctx.clone(),
                    state.root_path().map(ToOwned::to_owned),
                );
            }
            UiAction::OpenFolder(path) => {
                state.open_folder(&path);
            }
            UiAction::ClearRecentFolders => {
                state.clear_recent_folders();
            }
            UiAction::OpenFilePath { path, pin } => {
                state.open_file_path(&path, pin);
                if pin {
                    state.pending_editor_focus = true;
                }
            }
            UiAction::SaveActive => {
                if let Some(req) = state.save_active_tab() {
                    spawn_save_as_dialog(
                        background.dialog_sender(),
                        ctx.clone(),
                        req.tab_id,
                        req.initial_dir,
                        req.default_name,
                    );
                }
            }
            UiAction::SaveAsActive => {
                if let Some(req) = state.save_as_request_for_active() {
                    spawn_save_as_dialog(
                        background.dialog_sender(),
                        ctx.clone(),
                        req.tab_id,
                        req.initial_dir,
                        req.default_name,
                    );
                }
            }
            UiAction::SaveAll => {
                state.save_all_tabs();
            }
            UiAction::ToggleAutoSave => {
                state.toggle_auto_save();
            }
            UiAction::CloseEditorTab(idx) => {
                state.request_close_tab(idx);
            }
            UiAction::CloseActiveEditor => {
                state.request_close_active_tab();
            }
            UiAction::CloseFolder => {
                state.request_close_folder();
            }
            UiAction::CloseWindow => {
                state.request_close_window();
            }
            UiAction::ExitApp => {
                state.request_exit_app();
            }
            UiAction::ToggleMaximize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!state.is_maximized));
            }
            UiAction::MinimizeWindow => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            UiAction::StartWindowDrag => {
                ctx.stop_dragging();
                state.pending_pointer_release = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
            UiAction::StartWindowResize(direction) => {
                ctx.stop_dragging();
                state.pending_pointer_release = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
            UiAction::RevealInFileManager(path) => {
                if let Err(err) = reveal_in_file_manager(&path) {
                    state.set_error(err);
                }
            }
            UiAction::CopyPathToClipboard(path) => {
                if let Err(err) = write_clipboard_text(&path) {
                    state.set_error(err);
                }
            }
            UiAction::CopyRelativePathToClipboard(path) => {
                let relative = to_relative_path(state.root_path(), &path);
                if let Err(err) = write_clipboard_text(&relative) {
                    state.set_error(err);
                }
            }
            UiAction::OpenExternalUrl(url) => {
                if let Err(err) = open_external_url(&url) {
                    state.set_error(err);
                }
            }
            UiAction::OpenLocalFileLink(path) => {
                let target = Path::new(&path);
                if target.is_file() {
                    let resolved = fs::canonicalize(target)
                        .ok()
                        .and_then(|canonical| canonical.to_str().map(ToOwned::to_owned))
                        .unwrap_or(path);
                    state.open_file_path(&resolved, true);
                    state.pending_editor_focus = true;
                } else if !target.is_dir() {
                    state.set_error(AppError::PathResolution(format!(
                        "Linked file not found: {path}"
                    )));
                }
            }
            UiAction::OpenWelcome => {
                state.tabs.open_welcome();
                state.mark_session_dirty();
            }
            UiAction::ToggleMarkdownPreview(idx) => {
                if let Some(tab) = state.tabs.tabs.get_mut(idx) {
                    tab.is_markdown_preview = !tab.is_markdown_preview;
                }
            }
            UiAction::ToggleShowWelcomeOnStartup => {
                state.show_welcome_on_startup = !state.show_welcome_on_startup;
                state.mark_session_dirty();
            }
            UiAction::SpawnSaveAs(req) => {
                spawn_save_as_dialog(
                    background.dialog_sender(),
                    ctx.clone(),
                    req.tab_id,
                    req.initial_dir,
                    req.default_name,
                );
            }
            UiAction::EditorModified => {
                state.mark_editor_modified();
            }
            UiAction::EditorUndo => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                    && tab.buffer.undo()
                {
                    state.mark_editor_modified();
                }
                state.pending_editor_focus = true;
            }
            UiAction::EditorRedo => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                    && tab.buffer.redo()
                {
                    state.mark_editor_modified();
                }
                state.pending_editor_focus = true;
            }
            UiAction::EditorCut => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                {
                    let cut = tab.buffer.cut_selection_or_line();
                    ctx.copy_text(cut);
                    state.mark_editor_modified();
                }
                state.pending_editor_focus = true;
            }
            UiAction::EditorCopy => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                {
                    let copied = tab.buffer.copy_selection_or_line();
                    ctx.copy_text(copied);
                }
                state.pending_editor_focus = true;
            }
            UiAction::EditorPaste => {
                if let Ok(pasted) = read_clipboard_text()
                    && !pasted.is_empty()
                    && let Some(tab) = state
                        .tabs
                        .active_tab_mut()
                        .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                {
                    tab.buffer.paste_text(&pasted);
                    state.mark_editor_modified();
                }
                state.pending_editor_focus = true;
            }
            UiAction::EditorToggleLineComment => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                    && let Some((prefix, suffix)) = pairs::comment_tokens(tab.language)
                {
                    tab.buffer.toggle_line_comment(prefix, suffix);
                    state.mark_editor_modified();
                }
                state.pending_editor_focus = true;
            }
            UiAction::EditorSelectAll => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                {
                    tab.buffer.select_all();
                }
                state.pending_editor_focus = true;
            }
            UiAction::AgentTestModels => {
                if state.agent.is_testing {
                    continue;
                }
                let base_url = state.agent.config.base_url.trim().to_owned();
                if base_url.is_empty() {
                    state.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_URL,
                    );
                    state
                        .agent
                        .set_status(AgentStatusKind::Error, AGENT_STATUS_NO_URL);
                    continue;
                }
                let api_key = state.agent.config.api_key.trim().to_owned();
                state.agent.begin_test_models();
                spawn_agent_test_models(background.agent_sender(), ctx.clone(), base_url, api_key);
            }
            UiAction::AgentClearUnavailableCache => {
                state.clear_agent_unavailable_cache();
            }
            UiAction::AgentTogglePauseTyping => {
                if state.toggle_pause_agent_typing(Instant::now()).is_some() {
                    ctx.request_repaint();
                }
            }
            UiAction::AgentCancel => {
                state.cancel_agent_activity();
            }
            UiAction::AgentSolveCursorQuestion => {
                if state.agent.is_running {
                    continue;
                }
                if state.agent.is_typing() {
                    state.cancel_agent_activity();
                }
                let config = state.agent.config.clone().sanitized();
                if config.base_url.is_empty() {
                    state.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_URL,
                    );
                    state
                        .agent
                        .set_status(AgentStatusKind::Error, AGENT_STATUS_NO_URL);
                    continue;
                }
                if config.model_mode == AgentModelMode::Pinned && config.pinned_model.is_empty() {
                    state.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_MODEL,
                    );
                    state
                        .agent
                        .set_status(AgentStatusKind::Error, AGENT_STATUS_NO_MODEL);
                    continue;
                }
                let Some(tab) = state
                    .tabs
                    .active_tab()
                    .filter(|tab| !tab.is_welcome() && !tab.is_binary && !tab.is_markdown_preview)
                else {
                    state.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_TAB,
                    );
                    state
                        .agent
                        .set_status(AgentStatusKind::Error, AGENT_STATUS_NO_TAB);
                    continue;
                };
                let Some(extracted) = extract_nearby_question(&tab.buffer, tab.language) else {
                    state.push_agent_toast(
                        ToastKind::Error,
                        AGENT_TOAST_TITLE_NOTICE,
                        AGENT_STATUS_NO_QUESTION,
                    );
                    state
                        .agent
                        .set_status(AgentStatusKind::Error, AGENT_STATUS_NO_QUESTION);
                    continue;
                };
                let insert_char = resolve_agent_insert_char(
                    &tab.buffer,
                    extracted.start_line,
                    extracted.end_line,
                    tab.language,
                );
                let target = AgentCompletionTarget {
                    tab_id: tab.id.clone(),
                    insert_char,
                    expected_revision: tab.buffer.revision(),
                };
                let language = tab.language;
                let cooldowns = state.agent.model_cooldowns.clone();
                let (request_id, cancel_flag) = state.agent.begin_completion();
                spawn_agent_completion(
                    background.agent_sender(),
                    ctx.clone(),
                    AgentCompletionRequest {
                        request_id,
                        cancel_flag,
                        config,
                        extracted,
                        language,
                        tab_size: state.settings.tab_size,
                        cooldowns,
                        target,
                    },
                );
            }
            UiAction::CheckForUpdates => {
                if !state.updater.is_busy && state.updater.restart_at.is_none() {
                    state.updater.begin_check();
                    spawn_update_check(background.updater_sender(), ctx.clone(), false);
                }
            }
            UiAction::ZoomIn => {
                state.adjust_editor_zoom(1.0);
            }
            UiAction::ZoomOut => {
                state.adjust_editor_zoom(-1.0);
            }
            UiAction::ZoomReset => {
                state.reset_editor_zoom();
            }
            UiAction::ToggleWordWrap => {
                state.toggle_word_wrap();
            }
            UiAction::OpenQuickOpen => {
                state.open_quick_open();
                if let Some(root) = state.root_path().map(ToOwned::to_owned) {
                    let (req_id, cancel_flag) = state.search.next_quick_open_request();
                    spawn_quick_open_index(
                        background.search_sender(),
                        ctx.clone(),
                        root,
                        req_id,
                        cancel_flag,
                    );
                }
            }
            UiAction::OpenGlobalSearch => {
                state.open_global_search();
            }
            UiAction::OpenGoToLine => {
                state.open_go_to_line();
            }
            UiAction::SwitchTabNext => {
                state.switch_tab_relative(1);
            }
            UiAction::SwitchTabPrev => {
                state.switch_tab_relative(-1);
            }
            UiAction::SwitchTabIndex(idx) => {
                state.switch_tab_index(idx);
            }
            UiAction::CloseOtherTabs(idx) => {
                state.request_close_other_tabs(idx);
            }
            UiAction::CloseTabsToRight(idx) => {
                state.request_close_tabs_to_right(idx);
            }
            UiAction::CloseAllTabs => {
                state.request_close_all_tabs();
            }
            UiAction::ToggleTabSize => {
                state.toggle_tab_size();
            }
            UiAction::ToggleLineEnding => {
                state.toggle_line_ending();
            }
            UiAction::EditorDuplicateLine(down) => {
                if let Some(tab) = state
                    .tabs
                    .active_tab_mut()
                    .filter(|tab| !tab.is_binary && !tab.is_markdown_preview)
                {
                    tab.buffer.duplicate_lines(down);
                    state.mark_editor_modified();
                }
                state.pending_editor_focus = true;
            }
        }
    }
}
