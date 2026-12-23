use std::collections::{HashMap, HashSet};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize};

use crate::constants::agent::{
    AGENT_DEFAULT_TEMPERATURE, AGENT_MAX_TOKENS, AGENT_MAX_TOKENS_MAX, AGENT_MAX_TOKENS_MIN,
    AGENT_MODEL_AUTO_ID, AGENT_TEMPERATURE_MAX, AGENT_TEMPERATURE_MIN, TYPING_CPM_DEFAULT,
    TYPING_CPM_MAX, TYPING_CPM_MIN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentModelMode {
    #[default]
    Auto,
    Pinned,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskDifficulty {
    Simple,
    Medium,
    Hard,
}

fn default_true() -> bool {
    true
}

fn default_temperature() -> f32 {
    AGENT_DEFAULT_TEMPERATURE
}

fn default_max_tokens() -> u32 {
    AGENT_MAX_TOKENS
}

fn default_typing_cpm() -> u32 {
    TYPING_CPM_DEFAULT
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTypingConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_typing_cpm")]
    pub speed_cpm: u32,
    #[serde(default = "default_true")]
    pub allow_typos: bool,
    #[serde(default = "default_true")]
    pub arrow_corrections: bool,
}

impl Default for AgentTypingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            speed_cpm: TYPING_CPM_DEFAULT,
            allow_typos: true,
            arrow_corrections: true,
        }
    }
}

impl AgentTypingConfig {
    pub fn sanitized(mut self) -> Self {
        self.speed_cpm = self.speed_cpm.clamp(TYPING_CPM_MIN, TYPING_CPM_MAX);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModelOption {
    pub id: String,
    pub display_name: String,
}

impl AgentModelOption {
    pub fn new(id: impl Into<String>, display_name: impl Into<String>) -> Self {
        let id = id.into().trim().to_owned();
        let display_name = display_name.into().trim().to_owned();
        let resolved = if display_name.is_empty() {
            id.clone()
        } else {
            display_name
        };
        Self {
            id,
            display_name: resolved,
        }
    }

    pub fn label(&self) -> &str {
        if self.display_name.trim().is_empty() {
            &self.id
        } else {
            &self.display_name
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawAgentModelOption {
    Id(String),
    Full {
        id: String,
        #[serde(default, alias = "displayName", alias = "display_name")]
        display_name: Option<String>,
    },
}

impl<'de> Deserialize<'de> for AgentModelOption {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        match RawAgentModelOption::deserialize(deserializer)? {
            RawAgentModelOption::Id(id) => Ok(Self::new(id.clone(), id)),
            RawAgentModelOption::Full { id, display_name } => {
                let fallback = id.clone();
                Ok(Self::new(id, display_name.unwrap_or(fallback)))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfig {
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model_mode: AgentModelMode,
    #[serde(default)]
    pub pinned_model: String,
    #[serde(default)]
    pub available_models: Vec<AgentModelOption>,
    #[serde(default)]
    pub unavailable_models_cache: HashMap<String, HashMap<String, u64>>,
    #[serde(default = "default_true")]
    pub fallback_on_rate_limit: bool,
    #[serde(default)]
    pub ascii_only: bool,
    #[serde(default)]
    pub custom_prompt_enabled: bool,
    #[serde(default)]
    pub custom_prompt: String,
    #[serde(default = "default_true")]
    pub show_toasts: bool,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default)]
    pub typing: AgentTypingConfig,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            api_key: String::new(),
            model_mode: AgentModelMode::Auto,
            pinned_model: String::new(),
            available_models: Vec::new(),
            unavailable_models_cache: HashMap::new(),
            fallback_on_rate_limit: true,
            ascii_only: false,
            custom_prompt_enabled: false,
            custom_prompt: String::new(),
            show_toasts: true,
            temperature: AGENT_DEFAULT_TEMPERATURE,
            max_tokens: AGENT_MAX_TOKENS,
            typing: AgentTypingConfig::default(),
        }
    }
}

impl AgentConfig {
    pub fn model_display_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.available_models
            .iter()
            .find(|model| model.id == id)
            .map(AgentModelOption::label)
            .unwrap_or(id)
    }

    pub fn prune_expired_unavailable(&mut self, now_unix_sec: u64) -> bool {
        let mut changed = false;
        self.unavailable_models_cache.retain(|_, entries| {
            let before = entries.len();
            entries.retain(|_, expires_at| *expires_at > now_unix_sec);
            if entries.len() != before {
                changed = true;
            }
            if entries.is_empty() {
                changed = true;
                false
            } else {
                true
            }
        });
        changed
    }

    pub fn is_model_unavailable_cached(
        &self,
        base_url_key: &str,
        model_id: &str,
        now_unix_sec: u64,
    ) -> bool {
        self.unavailable_models_cache
            .get(base_url_key)
            .and_then(|entries| entries.get(model_id))
            .is_some_and(|expires_at| *expires_at > now_unix_sec)
    }

    pub fn active_unavailable_set(&self, base_url_key: &str, now_unix_sec: u64) -> HashSet<String> {
        self.unavailable_models_cache
            .get(base_url_key)
            .map(|entries| {
                entries
                    .iter()
                    .filter(|(_, expires_at)| **expires_at > now_unix_sec)
                    .map(|(model_id, _)| model_id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn unavailable_count_for(&self, base_url_key: &str, now_unix_sec: u64) -> usize {
        self.unavailable_models_cache
            .get(base_url_key)
            .map(|entries| {
                entries
                    .values()
                    .filter(|expires_at| **expires_at > now_unix_sec)
                    .count()
            })
            .unwrap_or(0)
    }

    pub fn mark_model_unavailable(
        &mut self,
        base_url_key: &str,
        model_id: &str,
        now_unix_sec: u64,
        ttl_sec: u64,
    ) {
        let key = base_url_key.trim();
        let model = model_id.trim();
        if key.is_empty() || model.is_empty() {
            return;
        }
        let expires_at = now_unix_sec.saturating_add(ttl_sec);
        self.unavailable_models_cache
            .entry(key.to_owned())
            .or_default()
            .insert(model.to_owned(), expires_at);
    }

    pub fn clear_unavailable_for(&mut self, base_url_key: &str) -> bool {
        self.unavailable_models_cache.remove(base_url_key).is_some()
    }

    pub fn sanitized(mut self) -> Self {
        self.base_url = self.base_url.trim().to_owned();
        self.api_key = self.api_key.trim().to_owned();
        self.pinned_model = self.pinned_model.trim().to_owned();
        self.temperature = self
            .temperature
            .clamp(AGENT_TEMPERATURE_MIN, AGENT_TEMPERATURE_MAX);
        self.max_tokens = self
            .max_tokens
            .clamp(AGENT_MAX_TOKENS_MIN, AGENT_MAX_TOKENS_MAX);
        self.typing = self.typing.sanitized();
        let mut deduped: Vec<AgentModelOption> = Vec::with_capacity(self.available_models.len());
        for model in self.available_models {
            let normalized = AgentModelOption::new(model.id, model.display_name);
            if !normalized.id.is_empty()
                && normalized.id != AGENT_MODEL_AUTO_ID
                && !deduped.iter().any(|existing| existing.id == normalized.id)
            {
                deduped.push(normalized);
            }
        }
        self.available_models = deduped;
        if self.model_mode == AgentModelMode::Pinned && self.pinned_model.is_empty() {
            if let Some(first) = self.available_models.first() {
                self.pinned_model = first.id.clone();
            } else {
                self.model_mode = AgentModelMode::Auto;
            }
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileScopeSummary {
    pub constants: Vec<String>,
    pub variables: Vec<String>,
    pub functions: Vec<String>,
}

impl FileScopeSummary {
    pub fn is_empty(&self) -> bool {
        self.constants.is_empty() && self.variables.is_empty() && self.functions.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedQuestion {
    pub question: String,
    pub context_before: String,
    pub context_after: String,
    pub scope_summary: FileScopeSummary,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCompletionTarget {
    pub tab_id: String,
    pub insert_char: usize,
    pub expected_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCompletionOutput {
    pub answer: String,
    pub model_used: String,
    pub fallback_from: Option<String>,
    pub difficulty: TaskDifficulty,
}

pub fn normalize_base_url_key(raw: &str) -> String {
    let mut url = raw.trim().trim_end_matches('/').to_owned();
    for suffix in ["/chat/completions", "/completions", "/models"] {
        if let Some(stripped) = url.strip_suffix(suffix) {
            url = stripped.trim_end_matches('/').to_owned();
        }
    }
    url
}

pub fn current_unix_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentJobResult {
    ModelsLoaded(Result<Vec<AgentModelOption>, String>),
    CompletionFinished {
        request_id: u64,
        target: AgentCompletionTarget,
        result: Result<AgentCompletionOutput, String>,
        cooldowns: HashMap<String, Instant>,
        unavailable_models: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AgentStatusKind {
    #[default]
    Idle,
    Busy,
    Success,
    Error,
}
