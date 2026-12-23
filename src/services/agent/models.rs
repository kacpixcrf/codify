use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde::Deserialize;

use crate::constants::agent::{
    AGENT_DIFFICULTY_HARD_CHARS, AGENT_DIFFICULTY_MEDIUM_CHARS, AGENT_MODEL_AUTO_ID,
};
use crate::i18n::en::AGENT_ERROR_NO_MODELS;
use crate::models::agent::{
    AgentConfig, AgentModelMode, AgentModelOption, ExtractedQuestion, TaskDifficulty,
};

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    id: String,
    #[serde(default, alias = "displayName", alias = "display_name")]
    display_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

pub fn classify_difficulty(extracted: &ExtractedQuestion) -> TaskDifficulty {
    let text = extracted.question.to_ascii_lowercase();
    let len = extracted.question.len() + extracted.context_before.len() / 2;

    let hard_signals = [
        "algorithm",
        "algorytm",
        "architecture",
        "architektura",
        "async",
        "concurrency",
        "dynamic programming",
        "graph",
        "graf",
        "optimize",
        "optymaliz",
        "recursive",
        "rekurenc",
        "refactor",
        "refaktoryz",
        "regex",
        "security",
        "thread",
        "watek",
        "websocket",
    ];
    let medium_signals = [
        "api",
        "array",
        "class",
        "fetch",
        "filter",
        "function",
        "funkcj",
        "klasa",
        "map(",
        "object",
        "obiekt",
        "petl",
        "promise",
        "query",
        "reduce",
        "sort",
        "sql",
        "tablic",
    ];

    let hard_hits = hard_signals
        .iter()
        .filter(|kw| text.contains(**kw))
        .count();
    let medium_hits = medium_signals
        .iter()
        .filter(|kw| text.contains(**kw))
        .count();

    if len >= AGENT_DIFFICULTY_HARD_CHARS || hard_hits >= 2 || (hard_hits >= 1 && medium_hits >= 1)
    {
        TaskDifficulty::Hard
    } else if len >= AGENT_DIFFICULTY_MEDIUM_CHARS || hard_hits >= 1 || medium_hits >= 2 {
        TaskDifficulty::Medium
    } else {
        TaskDifficulty::Simple
    }
}

pub fn is_chat_capable_model(model_id: &str) -> bool {
    let lower = model_id.to_ascii_lowercase();
    let blocked = [
        "embed",
        "embedding",
        "imagen",
        "veo",
        "whisper",
        "tts",
        "stt",
        "transcribe",
        "transcription",
        "audio",
        "speech",
        "realtime",
        "native-audio",
        "live",
        "moderation",
        "rerank",
        "dall-e",
        "aqa",
        "babbage",
        "davinci",
        "robotics",
        "computer-use",
        "lyria",
        "deep-research",
        "nano-banana",
        "image-gen",
        "-image",
        "image-preview",
        "music",
        "diffusion",
        "sora",
        "bark",
        "kokoro",
        "playai",
        "orpheus",
        "prompt-guard",
        "safeguard",
        "ocr",
    ];
    !blocked.iter().any(|token| lower.contains(token))
}

fn has_model_token(lower: &str, token: &str) -> bool {
    let bytes = lower.as_bytes();
    let token_bytes = token.as_bytes();
    let mut offset = 0;
    while let Some(rel) = lower[offset..].find(token) {
        let start = offset + rel;
        let end = start + token_bytes.len();
        let before_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        offset = start + 1;
        while !lower.is_char_boundary(offset) && offset < lower.len() {
            offset += 1;
        }
    }
    false
}

fn model_score(model_id: &str, difficulty: TaskDifficulty) -> i32 {
    let lower = model_id.to_ascii_lowercase();
    if !is_chat_capable_model(&lower) {
        return -1000;
    }

    let mut score = 0i32;
    if has_model_token(&lower, "coder") || has_model_token(&lower, "code") {
        score += 12;
    }
    if has_model_token(&lower, "preview") || has_model_token(&lower, "exp") {
        score -= 2;
    }
    if has_model_token(&lower, "instruct") || has_model_token(&lower, "chat") {
        score += 4;
    }

    match difficulty {
        TaskDifficulty::Simple => {
            if has_model_token(&lower, "flash-lite")
                || has_model_token(&lower, "nano")
                || has_model_token(&lower, "mini")
            {
                score += 40;
            }
            if has_model_token(&lower, "flash")
                || has_model_token(&lower, "instant")
                || has_model_token(&lower, "haiku")
            {
                score += 32;
            }
            if has_model_token(&lower, "8b")
                || has_model_token(&lower, "7b")
                || has_model_token(&lower, "3b")
            {
                score += 20;
            }
            if has_model_token(&lower, "pro")
                || has_model_token(&lower, "opus")
                || lower.contains("reason")
            {
                score += 8;
            }
        }
        TaskDifficulty::Medium => {
            if has_model_token(&lower, "flash-lite") || has_model_token(&lower, "mini") {
                score += 24;
            } else if has_model_token(&lower, "flash")
                || has_model_token(&lower, "sonnet")
                || has_model_token(&lower, "gpt-4o")
            {
                score += 36;
            } else if has_model_token(&lower, "medium")
                || has_model_token(&lower, "32b")
                || has_model_token(&lower, "14b")
            {
                score += 28;
            } else if has_model_token(&lower, "pro") || has_model_token(&lower, "70b") {
                score += 24;
            }
        }
        TaskDifficulty::Hard => {
            if has_model_token(&lower, "pro")
                || has_model_token(&lower, "thinking")
                || lower.contains("reason")
                || has_model_token(&lower, "opus")
                || has_model_token(&lower, "o3")
                || has_model_token(&lower, "o4")
                || has_model_token(&lower, "r1")
            {
                score += 44;
            }
            if has_model_token(&lower, "sonnet")
                || has_model_token(&lower, "405b")
                || has_model_token(&lower, "70b")
                || has_model_token(&lower, "gpt-5")
                || lower.contains("gpt-4")
            {
                score += 32;
            }
            if has_model_token(&lower, "flash") || has_model_token(&lower, "mini") {
                score += 12;
            }
        }
    }

    score
}

fn extract_model_version(model_id: &str) -> (u32, u32, u32) {
    let lower = model_id.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut best = (0u32, 0u32, 0u32);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let prev_ok = i == 0 || matches!(bytes[i - 1], b'-' | b'_' | b'/' | b'v');
            if !prev_ok {
                i += 1;
                continue;
            }
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if matches!(bytes.get(i).copied(), Some(b'b' | b'k' | b'm')) {
                continue;
            }
            let Ok(major) = lower[start..i].parse::<u32>() else {
                continue;
            };
            if major > 100 {
                continue;
            }
            let mut minor = 0u32;
            let mut patch = 0u32;
            if bytes.get(i) == Some(&b'.') {
                let m_start = i + 1;
                let mut j = m_start;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > m_start {
                    minor = lower[m_start..j].parse::<u32>().unwrap_or(0);
                    i = j;
                    if bytes.get(i) == Some(&b'.') {
                        let p_start = i + 1;
                        let mut k = p_start;
                        while k < bytes.len() && bytes[k].is_ascii_digit() {
                            k += 1;
                        }
                        if k > p_start {
                            patch = lower[p_start..k].parse::<u32>().unwrap_or(0);
                            i = k;
                        }
                    }
                }
            }
            let candidate = (major, minor, patch);
            if candidate > best {
                best = candidate;
            }
        } else {
            i += 1;
        }
    }
    best
}

pub fn rank_models_for_difficulty(
    models: &[AgentModelOption],
    difficulty: TaskDifficulty,
) -> Vec<String> {
    let mut ranked: Vec<(i32, (u32, u32, u32), &str)> = models
        .iter()
        .map(|model| model.id.as_str())
        .filter(|id| !id.is_empty() && *id != AGENT_MODEL_AUTO_ID)
        .map(|id| (model_score(id, difficulty), extract_model_version(id), id))
        .collect();
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(b.2))
    });

    let chat_only: Vec<String> = ranked
        .iter()
        .filter(|(score, _, _)| *score > -500)
        .map(|(_, _, id)| (*id).to_owned())
        .collect();
    if !chat_only.is_empty() {
        return chat_only;
    }
    ranked.into_iter().map(|(_, _, id)| id.to_owned()).collect()
}

pub fn build_candidate_models(
    config: &AgentConfig,
    discovered_models: &[AgentModelOption],
    difficulty: TaskDifficulty,
    cooldowns: &HashMap<String, Instant>,
    cached_unavailable: &HashSet<String>,
    now: Instant,
) -> Vec<String> {
    let ranked = rank_models_for_difficulty(discovered_models, difficulty);
    let mut active = Vec::new();
    let mut cooling = Vec::new();

    for model in ranked {
        if cached_unavailable.contains(&model) {
            continue;
        }
        let on_cooldown = cooldowns.get(&model).is_some_and(|until| *until > now);
        if on_cooldown {
            cooling.push(model);
        } else {
            active.push(model);
        }
    }

    match config.model_mode {
        AgentModelMode::Auto => {
            active.extend(cooling);
            active
        }
        AgentModelMode::Pinned => {
            let pinned = config.pinned_model.trim();
            if pinned.is_empty() {
                active.extend(cooling);
                return active;
            }
            let pinned_unavailable = cached_unavailable.contains(pinned);
            let mut candidates = Vec::new();
            if !pinned_unavailable || !config.fallback_on_rate_limit {
                candidates.push(pinned.to_owned());
            }
            if config.fallback_on_rate_limit {
                for model in active.into_iter().chain(cooling) {
                    if model != pinned {
                        candidates.push(model);
                    }
                }
            }
            candidates
        }
    }
}

fn resolve_model_display_name(entry: &ModelEntry, cleaned_id: &str) -> String {
    if let Some(display_name) = entry.display_name.as_deref().map(str::trim)
        && !display_name.is_empty()
    {
        return display_name.to_owned();
    }
    if let Some(name) = entry.name.as_deref().map(str::trim)
        && !name.is_empty()
        && !name.starts_with("models/")
        && name != entry.id.trim()
    {
        return name.to_owned();
    }
    cleaned_id.to_owned()
}

pub fn parse_models_json(body: &str) -> Result<Vec<AgentModelOption>, String> {
    let parsed: ModelsResponse =
        serde_json::from_str(body).map_err(|err| format!("Invalid models response: {err}"))?;
    let mut all_models: Vec<AgentModelOption> = Vec::with_capacity(parsed.data.len());
    for entry in parsed.data {
        let trimmed = entry.id.trim();
        let cleaned = trimmed.strip_prefix("models/").unwrap_or(trimmed);
        if !cleaned.is_empty()
            && cleaned != AGENT_MODEL_AUTO_ID
            && !all_models.iter().any(|existing| existing.id == cleaned)
        {
            let display_name = resolve_model_display_name(&entry, cleaned);
            all_models.push(AgentModelOption::new(cleaned, display_name));
        }
    }
    let mut models: Vec<AgentModelOption> = all_models
        .iter()
        .filter(|model| {
            is_chat_capable_model(&model.id) && is_chat_capable_model(model.label())
        })
        .cloned()
        .collect();
    if models.is_empty() {
        models = all_models;
    }
    models.sort_by(|a, b| {
        a.label()
            .to_ascii_lowercase()
            .cmp(&b.label().to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    if models.is_empty() {
        return Err(AGENT_ERROR_NO_MODELS.to_owned());
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn parses_models_and_strips_google_prefix() {
        let json = r#"{"data":[{"id":"models/gemini-2.5-flash","display_name":"Gemini 2.5 Flash"},{"id":"models/gemini-2.5-pro","name":"models/gemini-2.5-pro"},{"id":"openrouter/alpha","name":"Alpha Chat"},{"id":"gemini-2.5-flash"}]}"#;
        let models = parse_models_json(json);
        assert_eq!(
            models,
            Ok(vec![
                AgentModelOption::new("openrouter/alpha", "Alpha Chat"),
                AgentModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash"),
                AgentModelOption::new("gemini-2.5-pro", "gemini-2.5-pro"),
            ])
        );
    }

    #[test]
    fn classifies_difficulty_and_ranks_models() {
        let simple = ExtractedQuestion {
            question: "Stwórz zmienną `pensja = 4000`.".to_owned(),
            context_before: String::new(),
            context_after: String::new(),
            scope_summary: Default::default(),
            start_line: 0,
            end_line: 2,
        };
        let hard = ExtractedQuestion {
            question: "Zaimplementuj rekurencyjny algorytm optymalizacji grafu oraz async concurrency.".to_owned(),
            context_before: String::new(),
            context_after: String::new(),
            scope_summary: Default::default(),
            start_line: 0,
            end_line: 2,
        };
        assert_eq!(classify_difficulty(&simple), TaskDifficulty::Simple);
        assert_eq!(classify_difficulty(&hard), TaskDifficulty::Hard);

        let models = vec![
            AgentModelOption::new("gemini-2.5-pro", "Gemini 2.5 Pro"),
            AgentModelOption::new("gemini-2.5-flash-lite", "Gemini 2.5 Flash Lite"),
            AgentModelOption::new("text-embedding-004", "Text Embedding"),
        ];
        let simple_ranked = rank_models_for_difficulty(&models, TaskDifficulty::Simple);
        assert_eq!(
            simple_ranked.first().map(String::as_str),
            Some("gemini-2.5-flash-lite")
        );
        assert!(!simple_ranked.iter().any(|m| m.contains("embedding")));

        let hard_ranked = rank_models_for_difficulty(&models, TaskDifficulty::Hard);
        assert_eq!(hard_ranked.first().map(String::as_str), Some("gemini-2.5-pro"));
    }

    #[test]
    fn builds_candidate_chain_with_cooldown_and_pinned_fallback() {
        let now = Instant::now();
        let models = vec![
            AgentModelOption::new("gemini-2.5-flash-lite", "Gemini 2.5 Flash Lite"),
            AgentModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash"),
            AgentModelOption::new("gemini-2.5-pro", "Gemini 2.5 Pro"),
        ];
        let mut cooldowns = HashMap::new();
        cooldowns.insert("gemini-2.5-flash-lite".to_owned(), now + Duration::from_secs(32));

        let auto_cfg = AgentConfig {
            model_mode: AgentModelMode::Auto,
            available_models: models.clone(),
            ..AgentConfig::default()
        };
        let auto_candidates = build_candidate_models(
            &auto_cfg,
            &models,
            TaskDifficulty::Simple,
            &cooldowns,
            &HashSet::new(),
            now,
        );
        assert_eq!(
            auto_candidates.first().map(String::as_str),
            Some("gemini-2.5-flash")
        );

        let pinned_cfg = AgentConfig {
            model_mode: AgentModelMode::Pinned,
            pinned_model: "gemini-2.5-pro".to_owned(),
            fallback_on_rate_limit: true,
            available_models: models.clone(),
            ..AgentConfig::default()
        };
        let pinned_candidates = build_candidate_models(
            &pinned_cfg,
            &models,
            TaskDifficulty::Simple,
            &cooldowns,
            &HashSet::new(),
            now,
        );
        assert_eq!(
            pinned_candidates.first().map(String::as_str),
            Some("gemini-2.5-pro")
        );
        assert!(pinned_candidates.len() == 3);
        assert_eq!(pinned_cfg.pinned_model, "gemini-2.5-pro");
    }

    #[test]
    fn prefers_newer_versions_and_skips_cached_unavailable_models() {
        let models = vec![
            AgentModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash"),
            AgentModelOption::new("gemini-2.5-flash-lite", "Gemini 2.5 Flash Lite"),
            AgentModelOption::new("gemini-3.1-flash-lite", "Gemini 3.1 Flash Lite"),
            AgentModelOption::new("gemini-3.5-flash", "Gemini 3.5 Flash"),
            AgentModelOption::new("llama-3.3-70b-versatile", "Llama 3.3 70B"),
        ];
        assert_eq!(extract_model_version("gemini-3.5-flash"), (3, 5, 0));
        assert_eq!(extract_model_version("llama-3.3-70b-versatile"), (3, 3, 0));
        assert!(!has_model_token("gemini-2.5-flash", "mini"));
        assert!(has_model_token("gpt-4o-mini", "mini"));

        let ranked_medium = rank_models_for_difficulty(&models, TaskDifficulty::Medium);
        assert_eq!(
            ranked_medium,
            vec![
                "gemini-3.5-flash",
                "gemini-2.5-flash",
                "llama-3.3-70b-versatile",
                "gemini-3.1-flash-lite",
                "gemini-2.5-flash-lite",
            ]
        );

        let mut unavailable = HashSet::new();
        unavailable.insert("gemini-2.5-flash".to_owned());
        unavailable.insert("gemini-2.5-flash-lite".to_owned());
        let auto_cfg = AgentConfig {
            model_mode: AgentModelMode::Auto,
            available_models: models.clone(),
            ..AgentConfig::default()
        };
        let filtered = build_candidate_models(
            &auto_cfg,
            &models,
            TaskDifficulty::Medium,
            &HashMap::new(),
            &unavailable,
            Instant::now(),
        );
        assert!(!filtered.iter().any(|m| m.starts_with("gemini-2.5-")));
        assert_eq!(filtered.first().map(String::as_str), Some("gemini-3.5-flash"));

        let pinned_cfg = AgentConfig {
            model_mode: AgentModelMode::Pinned,
            pinned_model: "gemini-2.5-flash".to_owned(),
            fallback_on_rate_limit: true,
            available_models: models.clone(),
            ..AgentConfig::default()
        };
        let pinned_filtered = build_candidate_models(
            &pinned_cfg,
            &models,
            TaskDifficulty::Medium,
            &HashMap::new(),
            &unavailable,
            Instant::now(),
        );
        assert_eq!(
            pinned_filtered.first().map(String::as_str),
            Some("gemini-3.5-flash")
        );
    }

    #[test]
    fn filters_non_chat_models_from_google_ai_studio_list() {
        let json = r#"{"data":[
            {"id":"models/gemini-2.5-flash","display_name":"Gemini 2.5 Flash"},
            {"id":"models/text-embedding-004","display_name":"Text Embedding 004"},
            {"id":"models/gemini-2.0-flash-live-001","display_name":"Gemini 2.0 Flash Live"},
            {"id":"models/gemini-2.5-flash-preview-tts","display_name":"Gemini 2.5 Flash TTS"},
            {"id":"models/imagen-3.0-generate-002","display_name":"Imagen 3"},
            {"id":"models/gemini-2.5-flash-native-audio","display_name":"Gemini Native Audio"},
            {"id":"models/gemini-robotics-er-1.5","display_name":"Gemini Robotics"},
            {"id":"models/audio-transcribe-1","display_name":"Transcribe Model"},
            {"id":"models/gemma-3-27b-it","display_name":"Gemma 3 27B"}
        ]}"#;
        let models = parse_models_json(json);
        assert_eq!(
            models,
            Ok(vec![
                AgentModelOption::new("gemini-2.5-flash", "Gemini 2.5 Flash"),
                AgentModelOption::new("gemma-3-27b-it", "Gemma 3 27B"),
            ])
        );
    }
}
