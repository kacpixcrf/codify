use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::constants::agent::{AGENT_STATUS_MAX_CHARS, AGENT_UNAVAILABLE_CACHE_TTL_SEC};
use crate::editor::agent_typing::TypingSession;
use crate::i18n::en::{
    AGENT_DIFFICULTY_HARD, AGENT_DIFFICULTY_MEDIUM, AGENT_DIFFICULTY_SIMPLE,
    AGENT_MODELS_COUNT_PREFIX, AGENT_RUNNING_LABEL, AGENT_STATUS_CACHE_CLEARED,
    AGENT_STATUS_FALLBACK_NOTE, AGENT_STATUS_GENERATION_CANCELLED, AGENT_STATUS_INSERTED_PREFIX,
    AGENT_STATUS_READY, AGENT_STATUS_TYPING_CANCELLED, AGENT_TESTING_LABEL, AGENT_TYPING_LABEL,
    AGENT_TYPING_PAUSED_LABEL,
};
use crate::models::agent::{
    AgentConfig, AgentModelOption, AgentStatusKind, TaskDifficulty, current_unix_sec,
    normalize_base_url_key,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentCaretState {
    Inactive,
    Solid,
    BlinkOn,
    BlinkOff,
}

#[derive(Debug)]
pub struct AgentState {
    pub config: AgentConfig,
    pub config_dirty: bool,
    pub show_api_key: bool,
    pub is_testing: bool,
    pub is_running: bool,
    active_request_id: u64,
    cancel_flag: Option<Arc<AtomicBool>>,
    pub status_kind: AgentStatusKind,
    pub status_message: String,
    pub last_model_used: Option<String>,
    pub last_difficulty: Option<TaskDifficulty>,
    pub model_cooldowns: HashMap<String, Instant>,
    pub typing_session: Option<TypingSession>,
}

impl Default for AgentState {
    fn default() -> Self {
        Self {
            config: AgentConfig::default(),
            config_dirty: false,
            show_api_key: false,
            is_testing: false,
            is_running: false,
            active_request_id: 0,
            cancel_flag: None,
            status_kind: AgentStatusKind::Idle,
            status_message: AGENT_STATUS_READY.to_owned(),
            last_model_used: None,
            last_difficulty: None,
            model_cooldowns: HashMap::new(),
            typing_session: None,
        }
    }
}

impl AgentState {
    pub fn mark_config_dirty(&mut self) {
        self.config_dirty = true;
    }

    pub fn sanitize_config(&mut self) {
        self.config = self.config.clone().sanitized();
    }

    pub fn set_status(&mut self, kind: AgentStatusKind, message: impl Into<String>) {
        self.status_kind = kind;
        let raw = message.into();
        if raw.chars().count() > AGENT_STATUS_MAX_CHARS {
            let truncated: String = raw.chars().take(AGENT_STATUS_MAX_CHARS).collect();
            self.status_message = format!("{truncated}...");
        } else {
            self.status_message = raw;
        }
    }

    pub fn begin_test_models(&mut self) {
        self.is_testing = true;
        self.set_status(AgentStatusKind::Busy, AGENT_TESTING_LABEL);
    }

    pub fn finish_test_models(&mut self, result: Result<Vec<AgentModelOption>, String>) -> Option<String> {
        self.is_testing = false;
        match result {
            Ok(models) => {
                let count = models.len();
                self.config.available_models = models;
                let base_url_key = normalize_base_url_key(&self.config.base_url);
                self.config.clear_unavailable_for(&base_url_key);
                self.model_cooldowns.clear();
                self.mark_config_dirty();
                let msg = format!("{AGENT_MODELS_COUNT_PREFIX} {count}");
                self.set_status(AgentStatusKind::Success, msg.clone());
                Some(msg)
            }
            Err(err) => {
                self.set_status(AgentStatusKind::Error, err);
                None
            }
        }
    }

    pub fn record_unavailable_models(&mut self, models: &[String]) -> bool {
        if models.is_empty() {
            return false;
        }
        let base_url_key = normalize_base_url_key(&self.config.base_url);
        if base_url_key.is_empty() {
            return false;
        }
        let now_unix = current_unix_sec();
        let mut recorded = false;
        for model_id in models {
            if !model_id.trim().is_empty() {
                self.config.mark_model_unavailable(
                    &base_url_key,
                    model_id,
                    now_unix,
                    AGENT_UNAVAILABLE_CACHE_TTL_SEC,
                );
                recorded = true;
            }
        }
        if recorded {
            self.mark_config_dirty();
        }
        recorded
    }

    pub fn clear_unavailable_cache(&mut self) -> bool {
        let base_url_key = normalize_base_url_key(&self.config.base_url);
        let removed_cache = self.config.clear_unavailable_for(&base_url_key);
        let removed_cooldowns = !self.model_cooldowns.is_empty();
        self.model_cooldowns.clear();
        if removed_cache {
            self.mark_config_dirty();
        }
        self.set_status(AgentStatusKind::Success, AGENT_STATUS_CACHE_CLEARED);
        removed_cache || removed_cooldowns
    }

    pub fn begin_completion(&mut self) -> (u64, Arc<AtomicBool>) {
        if let Some(previous) = self.cancel_flag.take() {
            previous.store(true, Ordering::Release);
        }
        self.active_request_id = self.active_request_id.wrapping_add(1);
        let flag = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&flag));
        self.is_running = true;
        self.set_status(AgentStatusKind::Busy, AGENT_RUNNING_LABEL);
        (self.active_request_id, flag)
    }

    pub fn is_active_request(&self, request_id: u64) -> bool {
        self.is_running && self.active_request_id == request_id
    }

    pub fn finish_completion(
        &mut self,
        model_used: String,
        fallback_from: Option<String>,
        difficulty: TaskDifficulty,
    ) -> String {
        self.is_running = false;
        self.cancel_flag = None;
        self.last_model_used = Some(model_used.clone());
        self.last_difficulty = Some(difficulty);
        let diff_label = match difficulty {
            TaskDifficulty::Simple => AGENT_DIFFICULTY_SIMPLE,
            TaskDifficulty::Medium => AGENT_DIFFICULTY_MEDIUM,
            TaskDifficulty::Hard => AGENT_DIFFICULTY_HARD,
        };
        let used_label = self.config.model_display_name(&model_used).to_owned();
        let message = if let Some(failed) = fallback_from {
            let failed_label = self.config.model_display_name(&failed).to_owned();
            format!(
                "{AGENT_STATUS_INSERTED_PREFIX} {used_label} ({diff_label}, {AGENT_STATUS_FALLBACK_NOTE} {failed_label})."
            )
        } else {
            format!("{AGENT_STATUS_INSERTED_PREFIX} {used_label} ({diff_label}).")
        };
        self.set_status(AgentStatusKind::Success, message.clone());
        message
    }

    pub fn is_typing(&self) -> bool {
        self.typing_session.is_some()
    }

    pub fn is_typing_paused(&self) -> bool {
        self.typing_session
            .as_ref()
            .is_some_and(TypingSession::is_paused)
    }

    pub fn agent_caret_state(&self, tab_id: &str, now: Instant) -> (AgentCaretState, Option<Duration>) {
        let Some(session) = self.typing_session.as_ref() else {
            return (AgentCaretState::Inactive, None);
        };
        if session.is_paused() || session.tab_id() != tab_id {
            return (AgentCaretState::Inactive, None);
        }
        if !session.is_thinking_pause() {
            (AgentCaretState::Solid, None)
        } else {
            let state = if session.caret_blink_on(now) {
                AgentCaretState::BlinkOn
            } else {
                AgentCaretState::BlinkOff
            };
            (state, session.next_caret_blink_wait(now))
        }
    }

    pub fn begin_typing(&mut self, session: TypingSession) {
        self.is_running = false;
        self.cancel_flag = None;
        self.typing_session = Some(session);
        self.set_status(AgentStatusKind::Busy, AGENT_TYPING_LABEL);
    }

    pub fn toggle_pause_typing(&mut self, now: Instant) -> Option<bool> {
        let paused = self.typing_session.as_mut()?.toggle_pause(now);
        if paused {
            self.set_status(AgentStatusKind::Idle, AGENT_TYPING_PAUSED_LABEL);
        } else {
            self.set_status(AgentStatusKind::Busy, AGENT_TYPING_LABEL);
        }
        Some(paused)
    }

    pub fn sync_typing_speed(&mut self, now: Instant) -> bool {
        let speed_cpm = self.config.typing.speed_cpm;
        self.typing_session
            .as_mut()
            .is_some_and(|session| session.set_speed_cpm(speed_cpm, now))
    }

    pub fn cancel_completion(&mut self) -> bool {
        if !self.is_running {
            return false;
        }
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Release);
        }
        self.is_running = false;
        self.active_request_id = self.active_request_id.wrapping_add(1);
        self.set_status(AgentStatusKind::Idle, AGENT_STATUS_GENERATION_CANCELLED);
        true
    }

    pub fn cancel_typing(&mut self) -> bool {
        if self.typing_session.take().is_some() {
            self.set_status(AgentStatusKind::Idle, AGENT_STATUS_TYPING_CANCELLED);
            true
        } else {
            false
        }
    }

    pub fn cancel_active_or_typing(&mut self) -> bool {
        if self.cancel_typing() {
            true
        } else {
            self.cancel_completion()
        }
    }

    pub fn fail_completion(&mut self, error: String) {
        self.is_running = false;
        self.cancel_flag = None;
        self.set_status(AgentStatusKind::Error, error);
    }

    pub fn merge_cooldowns(&mut self, updates: HashMap<String, Instant>) {
        let now = Instant::now();
        self.model_cooldowns.retain(|_, until| *until > now);
        for (model, until) in updates {
            if until > now {
                self.model_cooldowns
                    .entry(model)
                    .and_modify(|existing| {
                        if until > *existing {
                            *existing = until;
                        }
                    })
                    .or_insert(until);
            }
        }
    }
}
