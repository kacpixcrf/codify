use serde::Deserialize;

use crate::constants::agent::AGENT_ERROR_DESC_MAX_CHARS;
use crate::i18n::en::{
    AGENT_ERROR_HTTP_PREFIX, AGENT_TOAST_DESC_AUTH_FAILED, AGENT_TOAST_DESC_PROVIDER_ERROR,
    AGENT_TOAST_DESC_RATE_LIMIT, AGENT_TOAST_TITLE_AUTH_FAILED, AGENT_TOAST_TITLE_ERROR,
    AGENT_TOAST_TITLE_PROVIDER_ERROR, AGENT_TOAST_TITLE_RATE_LIMIT, AGENT_TOAST_TITLE_UNAVAILABLE,
};

#[derive(Debug, Clone)]
pub enum RequestFailure {
    Retryable { status: Option<u16>, message: String },
    Fatal(String),
}

impl RequestFailure {
    pub fn message(&self) -> &str {
        match self {
            Self::Retryable { message, .. } | Self::Fatal(message) => message,
        }
    }

    pub fn is_rate_limit(&self) -> bool {
        matches!(self, Self::Retryable { status: Some(429), .. })
            || is_rate_limit_message(self.message())
    }

    pub fn is_unavailable(&self) -> bool {
        matches!(self, Self::Retryable { status: Some(404), .. })
            || is_unavailable_message(self.message())
    }
}

#[derive(Debug, Deserialize)]
struct ApiErrorEnvelope {
    error: ApiErrorBody,
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    #[serde(default)]
    message: String,
}

pub fn is_rate_limit_message(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("rate limit")
        || lower.contains("too many requests")
        || lower.contains("quota")
        || lower.contains("rpm")
        || lower.contains("resource_exhausted")
        || lower.contains("overloaded")
}

pub fn is_unavailable_message(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("no longer available")
        || lower.contains("not found")
        || lower.contains("deprecated")
        || lower.contains("does not exist")
        || lower.contains("model_not_found")
        || lower.contains("is not supported for")
}

pub fn truncate_clean(text: &str, max_chars: usize) -> String {
    let single_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if single_line.chars().count() <= max_chars {
        return single_line;
    }
    let keep = max_chars.saturating_sub(3);
    let prefix: String = single_line.chars().take(keep).collect();
    format!("{}...", prefix.trim_end())
}

fn extract_json_error_detail(body: &str) -> Option<String> {
    if let Ok(parsed) = serde_json::from_str::<ApiErrorEnvelope>(body) {
        let msg = parsed.error.message.trim();
        if !msg.is_empty() {
            return Some(msg.replace("models/", ""));
        }
    }
    if let Ok(list) = serde_json::from_str::<Vec<ApiErrorEnvelope>>(body)
        && let Some(first) = list
            .into_iter()
            .map(|item| item.error.message)
            .find(|msg| !msg.trim().is_empty())
    {
        return Some(first.trim().replace("models/", ""));
    }
    None
}

pub fn extract_api_error_message(status: u16, body: &str) -> String {
    if let Some(detail) = extract_json_error_detail(body) {
        return format!(
            "{AGENT_ERROR_HTTP_PREFIX} {status}: {}",
            truncate_clean(&detail, AGENT_ERROR_DESC_MAX_CHARS)
        );
    }
    let trimmed = body.trim();
    if trimmed.is_empty() || trimmed.starts_with('{') || trimmed.starts_with('[') {
        format!("{AGENT_ERROR_HTTP_PREFIX} {status}")
    } else {
        format!(
            "{AGENT_ERROR_HTTP_PREFIX} {status}: {}",
            truncate_clean(trimmed, AGENT_ERROR_DESC_MAX_CHARS)
        )
    }
}

pub fn summarize_agent_error(raw: &str) -> (String, String) {
    let cleaned = raw.trim();
    let lower = cleaned.to_ascii_lowercase();
    let detail = cleaned
        .split_once(':')
        .map(|(_, rest)| rest.trim())
        .filter(|rest| !rest.is_empty() && !rest.starts_with('{') && !rest.starts_with('['))
        .unwrap_or(cleaned);

    if lower.starts_with("http 401")
        || lower.starts_with("http 403")
        || lower.contains("invalid api key")
        || lower.contains("unauthorized")
    {
        return (
            AGENT_TOAST_TITLE_AUTH_FAILED.to_owned(),
            AGENT_TOAST_DESC_AUTH_FAILED.to_owned(),
        );
    }
    if lower.starts_with("http 429") || is_rate_limit_message(&lower) {
        return (
            AGENT_TOAST_TITLE_RATE_LIMIT.to_owned(),
            AGENT_TOAST_DESC_RATE_LIMIT.to_owned(),
        );
    }
    if lower.starts_with("http 404") || is_unavailable_message(&lower) {
        return (
            AGENT_TOAST_TITLE_UNAVAILABLE.to_owned(),
            truncate_clean(detail, AGENT_ERROR_DESC_MAX_CHARS),
        );
    }
    if lower.starts_with("http 500")
        || lower.starts_with("http 502")
        || lower.starts_with("http 503")
        || lower.starts_with("http 504")
    {
        return (
            AGENT_TOAST_TITLE_PROVIDER_ERROR.to_owned(),
            AGENT_TOAST_DESC_PROVIDER_ERROR.to_owned(),
        );
    }
    (
        AGENT_TOAST_TITLE_ERROR.to_owned(),
        truncate_clean(detail, AGENT_ERROR_DESC_MAX_CHARS),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_google_array_error_and_marks_unavailable() {
        let body = r#"[{"error":{"code":404,"message":"This model models/gemini-2.5-flash is no longer available to new users. Please update your code."}}]"#;
        let extracted = extract_api_error_message(404, body);
        assert_eq!(
            extracted,
            "HTTP 404: This model gemini-2.5-flash is no longer available to new users. Please update your code."
        );
        let (title, desc) = summarize_agent_error(&extracted);
        assert_eq!(title, AGENT_TOAST_TITLE_UNAVAILABLE);
        assert!(desc.contains("gemini-2.5-flash"));
        assert!(!desc.contains('['));
        assert!(!desc.contains('{'));

        let failure = RequestFailure::Retryable {
            status: Some(404),
            message: extracted,
        };
        assert!(failure.is_unavailable());
        assert!(!failure.is_rate_limit());

        let (rl_title, _) = summarize_agent_error("HTTP 429: Resource exhausted");
        assert_eq!(rl_title, AGENT_TOAST_TITLE_RATE_LIMIT);
    }
}
