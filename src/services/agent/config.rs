use std::fs;
use std::path::{Path, PathBuf};

use crate::constants::session::AGENT_CONFIG_FILE_NAME;
use crate::error::AppError;
use crate::models::agent::{AgentConfig, current_unix_sec};
use crate::services::settings::resolve_config_dir_path;

pub fn resolve_agent_config_file_path() -> Result<PathBuf, AppError> {
    Ok(resolve_config_dir_path()?.join(AGENT_CONFIG_FILE_NAME))
}

pub fn load_agent_config() -> Result<AgentConfig, AppError> {
    let path = resolve_agent_config_file_path()?;
    load_agent_config_from_path(&path)
}

pub fn save_agent_config(config: &AgentConfig) -> Result<(), AppError> {
    let path = resolve_agent_config_file_path()?;
    save_agent_config_to_path(&path, config)
}

pub fn load_agent_config_from_path(path: &Path) -> Result<AgentConfig, AppError> {
    if !path.is_file() {
        return Ok(AgentConfig::default());
    }
    let raw = fs::read_to_string(path)?;
    let parsed: AgentConfig = serde_json::from_str(&raw)?;
    let mut sanitized = parsed.sanitized();
    sanitized.prune_expired_unavailable(current_unix_sec());
    Ok(sanitized)
}

pub fn save_agent_config_to_path(path: &Path, config: &AgentConfig) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let serialized = serde_json::to_string_pretty(&config.clone().sanitized())?;
    fs::write(path, serialized.as_bytes())?;
    restrict_file_permissions(path);
    Ok(())
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o600);
        let _ = fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::agent::{AgentModelMode, AgentModelOption, AgentTypingConfig};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn saves_loads_and_sanitizes_agent_config() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("codify_agent_cfg_test_{nanos}"));
        let path = dir.join("agent_config.json");

        let input = AgentConfig {
            base_url: "  https://generativelanguage.googleapis.com/v1beta/openai  ".to_owned(),
            api_key: "  secret-key  ".to_owned(),
            model_mode: AgentModelMode::Pinned,
            pinned_model: "  gemini-2.5-flash  ".to_owned(),
            available_models: vec![
                AgentModelOption::new("auto", "Auto"),
                AgentModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash"),
                AgentModelOption::new("gemini-2.5-flash", "Duplicate"),
                AgentModelOption::new(" ", " "),
            ],
            unavailable_models_cache: std::collections::HashMap::new(),
            fallback_on_rate_limit: true,
            ascii_only: true,
            custom_prompt_enabled: false,
            custom_prompt: "Write beginner-friendly code".to_owned(),
            show_toasts: true,
            temperature: 9.0,
            max_tokens: 1,
            typing: AgentTypingConfig {
                enabled: true,
                speed_cpm: 4096,
                allow_typos: false,
                arrow_corrections: true,
            },
        };

        let save_res = save_agent_config_to_path(&path, &input);
        assert!(save_res.is_ok());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let meta = fs::metadata(&path);
            assert!(meta.is_ok());
            if let Ok(m) = meta {
                assert_eq!(m.permissions().mode() & 0o777, 0o600);
            }
        }

        let loaded = load_agent_config_from_path(&path);
        assert!(loaded.is_ok());
        if let Ok(cfg) = loaded {
            assert_eq!(
                cfg.base_url,
                "https://generativelanguage.googleapis.com/v1beta/openai"
            );
            assert_eq!(cfg.api_key, "secret-key");
            assert_eq!(cfg.pinned_model, "gemini-2.5-flash");
            assert_eq!(
                cfg.available_models,
                vec![AgentModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash")]
            );
            assert!((cfg.temperature - 1.0).abs() < f32::EPSILON);
            assert_eq!(cfg.max_tokens, 128);
            assert!(cfg.ascii_only);
            assert!(!cfg.custom_prompt_enabled);
            assert_eq!(cfg.custom_prompt, "Write beginner-friendly code");
            assert_eq!(cfg.typing.speed_cpm, 2048);
            assert!(!cfg.typing.allow_typos);
            assert!(cfg.typing.arrow_corrections);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_legacy_agent_config_without_typing_field() {
        let raw = r#"{"baseUrl":"http://localhost:11434/v1","apiKey":"","modelMode":"auto","pinnedModel":"","availableModels":[],"fallbackOnRateLimit":true,"showToasts":true,"temperature":0.2,"maxTokens":1024}"#;
        let parsed: Result<AgentConfig, _> = serde_json::from_str(raw);
        assert!(parsed.is_ok());
        if let Ok(cfg) = parsed {
            assert!(!cfg.ascii_only);
            assert!(!cfg.custom_prompt_enabled);
            assert!(cfg.custom_prompt.is_empty());
            assert!(cfg.typing.enabled);
            assert_eq!(cfg.typing.speed_cpm, 256);
            assert!(cfg.typing.allow_typos);
            assert!(cfg.typing.arrow_corrections);
            assert!(cfg.unavailable_models_cache.is_empty());
        }
    }

    #[test]
    fn persists_unavailable_cache_and_prunes_expired_entries_on_load() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("codify_agent_cache_test_{nanos}"));
        let path = dir.join("agent_config.json");
        let now = current_unix_sec();
        let base = "https://example.com/v1";

        let mut cfg = AgentConfig {
            base_url: base.to_owned(),
            ..AgentConfig::default()
        };
        cfg.mark_model_unavailable(base, "active-old-model", now, 4096);
        cfg.unavailable_models_cache
            .entry(base.to_owned())
            .or_default()
            .insert("expired-model".to_owned(), now.saturating_sub(1));

        assert!(save_agent_config_to_path(&path, &cfg).is_ok());

        let loaded = load_agent_config_from_path(&path);
        assert!(loaded.is_ok());
        if let Ok(loaded_cfg) = loaded {
            assert!(loaded_cfg.is_model_unavailable_cached(base, "active-old-model", now));
            assert!(!loaded_cfg.is_model_unavailable_cached(base, "expired-model", now));
            assert_eq!(loaded_cfg.unavailable_count_for(base, now), 1);
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
