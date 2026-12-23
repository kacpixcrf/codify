use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ureq::Agent;

use crate::constants::agent::{
    AGENT_HTTP_CONNECT_TIMEOUT_SEC, AGENT_HTTP_GLOBAL_TIMEOUT_SEC, AGENT_MAX_FALLBACK_ATTEMPTS,
    AGENT_MAX_RESPONSE_BYTES, AGENT_RATE_LIMIT_COOLDOWN_SEC, AGENT_UNAVAILABLE_COOLDOWN_SEC,
};
use crate::i18n::en::{AGENT_ERROR_NO_MODELS, AGENT_STATUS_GENERATION_CANCELLED};
use crate::models::agent::{
    AgentCompletionOutput, AgentConfig, AgentModelMode, AgentModelOption, ExtractedQuestion,
    current_unix_sec, normalize_base_url_key,
};
use crate::models::editor::LanguageId;
use crate::services::agent::error::{
    RequestFailure, extract_api_error_message, is_rate_limit_message, is_unavailable_message,
};
use crate::services::agent::models::{
    build_candidate_models, classify_difficulty, parse_models_json,
};
use crate::services::agent::prompt::{
    ChatCompletionRequest, ChatMessage, build_system_prompt, format_user_prompt,
    normalize_indentation, parse_completion_json, transliterate_to_ascii,
};
use crate::services::agent::sanitize::strip_redeclared_top_level_decls;

pub fn normalize_base_url(raw: &str) -> String {
    normalize_base_url_key(raw)
}

fn build_http_agent() -> Agent {
    let config = Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(AGENT_HTTP_CONNECT_TIMEOUT_SEC)))
        .timeout_global(Some(Duration::from_secs(AGENT_HTTP_GLOBAL_TIMEOUT_SEC)))
        .build();
    config.into()
}

pub fn fetch_models(base_url: &str, api_key: &str) -> Result<Vec<AgentModelOption>, String> {
    let normalized = normalize_base_url(base_url);
    if normalized.is_empty() {
        return Err("Base URL cannot be empty.".to_owned());
    }
    let url = format!("{normalized}/models");
    let agent = build_http_agent();
    let mut request = agent.get(&url);
    if !api_key.trim().is_empty() {
        request = request.header("Authorization", &format!("Bearer {}", api_key.trim()));
    }
    let mut response = request.call().map_err(|err| err.to_string())?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(AGENT_MAX_RESPONSE_BYTES)
        .read_to_string()
        .map_err(|err| err.to_string())?;

    if !(200..300).contains(&status) {
        return Err(extract_api_error_message(status, &body));
    }
    parse_models_json(&body)
}

struct CompletionParams<'a> {
    base_url: &'a str,
    api_key: &'a str,
    system_prompt: &'a str,
    user_prompt: &'a str,
    temperature: f32,
    max_tokens: u32,
}

fn request_completion_once(
    agent: &Agent,
    model: &str,
    params: &CompletionParams<'_>,
) -> Result<String, RequestFailure> {
    let url = format!("{}/chat/completions", params.base_url);
    let payload = ChatCompletionRequest {
        model,
        messages: [
            ChatMessage {
                role: "system",
                content: params.system_prompt,
            },
            ChatMessage {
                role: "user",
                content: params.user_prompt,
            },
        ],
        temperature: params.temperature,
        max_tokens: params.max_tokens,
    };

    let mut request = agent.post(&url).header("Content-Type", "application/json");
    if !params.api_key.trim().is_empty() {
        request = request.header("Authorization", &format!("Bearer {}", params.api_key.trim()));
    }
    let mut response = request
        .send_json(&payload)
        .map_err(|err| RequestFailure::Retryable {
            status: None,
            message: err.to_string(),
        })?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(AGENT_MAX_RESPONSE_BYTES)
        .read_to_string()
        .map_err(|err| RequestFailure::Fatal(err.to_string()))?;

    if !(200..300).contains(&status) {
        let message = extract_api_error_message(status, &body);
        if status == 404
            || status == 429
            || status == 500
            || status == 502
            || status == 503
            || status == 504
            || is_rate_limit_message(&message)
            || is_unavailable_message(&message)
        {
            return Err(RequestFailure::Retryable {
                status: Some(status),
                message,
            });
        }
        return Err(RequestFailure::Fatal(message));
    }

    parse_completion_json(&body).map_err(RequestFailure::Fatal)
}

pub struct CompletionJobInput<'a> {
    pub config: &'a AgentConfig,
    pub extracted: &'a ExtractedQuestion,
    pub language: LanguageId,
    pub tab_size: usize,
}

pub fn complete_with_fallback(
    input: CompletionJobInput<'_>,
    cooldowns: &mut HashMap<String, Instant>,
    unavailable_models: &mut Vec<String>,
    cancel_flag: &AtomicBool,
) -> Result<AgentCompletionOutput, String> {
    let CompletionJobInput {
        config,
        extracted,
        language,
        tab_size,
    } = input;
    if cancel_flag.load(Ordering::Acquire) {
        return Err(AGENT_STATUS_GENERATION_CANCELLED.to_owned());
    }
    let normalized = normalize_base_url(&config.base_url);
    if normalized.is_empty() {
        return Err("Base URL cannot be empty.".to_owned());
    }

    let discovered = if config.available_models.is_empty()
        && (config.model_mode == AgentModelMode::Auto || config.fallback_on_rate_limit)
    {
        fetch_models(&normalized, &config.api_key).unwrap_or_default()
    } else {
        config.available_models.clone()
    };

    if cancel_flag.load(Ordering::Acquire) {
        return Err(AGENT_STATUS_GENERATION_CANCELLED.to_owned());
    }

    let difficulty = classify_difficulty(extracted);
    let cached_unavailable = config.active_unavailable_set(&normalized, current_unix_sec());
    let candidates = build_candidate_models(
        config,
        &discovered,
        difficulty,
        cooldowns,
        &cached_unavailable,
        Instant::now(),
    );
    if candidates.is_empty() {
        return Err(AGENT_ERROR_NO_MODELS.to_owned());
    }

    let custom_prompt = config
        .custom_prompt_enabled
        .then_some(config.custom_prompt.as_str());
    let system_prompt = build_system_prompt(config.ascii_only, custom_prompt);
    let user_prompt = format_user_prompt(extracted, language, tab_size);
    let params = CompletionParams {
        base_url: &normalized,
        api_key: &config.api_key,
        system_prompt: &system_prompt,
        user_prompt: &user_prompt,
        temperature: config.temperature,
        max_tokens: config.max_tokens,
    };
    let agent = build_http_agent();
    let attempts = candidates.len().min(AGENT_MAX_FALLBACK_ATTEMPTS);
    let mut first_failed_model: Option<String> = None;
    let mut last_error = String::new();

    for model in candidates.into_iter().take(attempts) {
        if cancel_flag.load(Ordering::Acquire) {
            return Err(AGENT_STATUS_GENERATION_CANCELLED.to_owned());
        }
        match request_completion_once(&agent, &model, &params) {
            Ok(answer) => {
                if cancel_flag.load(Ordering::Acquire) {
                    return Err(AGENT_STATUS_GENERATION_CANCELLED.to_owned());
                }
                let transliterated = if config.ascii_only {
                    transliterate_to_ascii(&answer)
                } else {
                    answer
                };
                let normalized_answer = normalize_indentation(&transliterated, tab_size);
                let final_answer = strip_redeclared_top_level_decls(
                    &normalized_answer,
                    &extracted.scope_summary,
                    language,
                );
                return Ok(AgentCompletionOutput {
                    answer: final_answer,
                    model_used: model,
                    fallback_from: first_failed_model,
                    difficulty,
                });
            }
            Err(failure) => {
                let is_unavail = failure.is_unavailable();
                let is_rl = failure.is_rate_limit();
                if is_unavail {
                    cooldowns.insert(
                        model.clone(),
                        Instant::now() + Duration::from_secs(AGENT_UNAVAILABLE_COOLDOWN_SEC),
                    );
                    if !unavailable_models.iter().any(|item| item == &model) {
                        unavailable_models.push(model.clone());
                    }
                } else if is_rl {
                    cooldowns.insert(
                        model.clone(),
                        Instant::now() + Duration::from_secs(AGENT_RATE_LIMIT_COOLDOWN_SEC),
                    );
                }
                last_error = failure.message().to_owned();
                match failure {
                    RequestFailure::Retryable { .. } => {
                        if first_failed_model.is_none() {
                            first_failed_model = Some(model);
                        }
                    }
                    RequestFailure::Fatal(msg) => return Err(msg),
                }
            }
        }
    }

    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_openai_compatible_urls() {
        assert_eq!(
            normalize_base_url("https://generativelanguage.googleapis.com/v1beta/openai/"),
            "https://generativelanguage.googleapis.com/v1beta/openai"
        );
        assert_eq!(
            normalize_base_url("http://localhost:11434/v1/chat/completions"),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            normalize_base_url("https://api.groq.com/openai/v1/models"),
            "https://api.groq.com/openai/v1"
        );
    }
}
