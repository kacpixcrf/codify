use serde::{Deserialize, Serialize};

use crate::constants::agent::{
    AGENT_ASCII_ONLY_PROMPT_RULE, AGENT_CUSTOM_PROMPT_HEADER, AGENT_SYSTEM_PROMPT,
};
use crate::constants::editor::{TAB_SIZE, TAB_SIZE_LARGE};
use crate::i18n::en::AGENT_ERROR_EMPTY_RESPONSE;
use crate::models::agent::ExtractedQuestion;
use crate::models::editor::LanguageId;

#[derive(Debug, Serialize)]
pub struct ChatCompletionRequest<'a> {
    pub model: &'a str,
    pub messages: [ChatMessage<'a>; 2],
    pub temperature: f32,
    pub max_tokens: u32,
}

#[derive(Debug, Serialize)]
pub struct ChatMessage<'a> {
    pub role: &'a str,
    pub content: &'a str,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    #[serde(default)]
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct ChatChoiceMessage {
    #[serde(default)]
    content: Option<String>,
}

pub fn parse_completion_json(body: &str) -> Result<String, String> {
    let parsed: ChatCompletionResponse =
        serde_json::from_str(body).map_err(|err| format!("Invalid completion response: {err}"))?;
    let content = parsed
        .choices
        .into_iter()
        .find_map(|choice| choice.message.content)
        .unwrap_or_default();
    let without_reasoning = strip_reasoning_blocks(&content);
    let cleaned = strip_markdown_fences(&without_reasoning);
    if cleaned.trim().is_empty() {
        return Err(AGENT_ERROR_EMPTY_RESPONSE.to_owned());
    }
    Ok(cleaned)
}

pub fn strip_reasoning_blocks(raw: &str) -> String {
    let mut current = raw.to_owned();
    for tag in ["thought", "think", "reasoning"] {
        let open_tag = format!("<{tag}>");
        let close_tag = format!("</{tag}>");
        loop {
            let lower = current.to_ascii_lowercase();
            let Some(start) = lower.find(&open_tag) else {
                break;
            };
            let after_open = start + open_tag.len();
            if let Some(rel_end) = lower[after_open..].find(&close_tag) {
                let end = after_open + rel_end + close_tag.len();
                current.replace_range(start..end, "");
            } else {
                current.truncate(start);
                break;
            }
        }
    }
    current.trim_matches(['\r', '\n']).trim_end().to_owned()
}

pub fn strip_markdown_fences(raw: &str) -> String {
    let trimmed = raw.trim_matches(['\r', '\n']).trim_end();
    let leading_trimmed = trimmed.trim_start();
    let Some(after_open) = leading_trimmed.strip_prefix("```") else {
        return trimmed.to_owned();
    };
    let Some(newline_idx) = after_open.find('\n') else {
        return leading_trimmed.trim_end_matches("```").trim().to_owned();
    };
    let body = &after_open[newline_idx + 1..];
    if let Some(close_idx) = body.rfind("```") {
        body[..close_idx].trim_matches(['\r', '\n']).to_owned()
    } else {
        body.trim_matches(['\r', '\n']).to_owned()
    }
}

pub fn build_system_prompt(ascii_only: bool, custom_prompt: Option<&str>) -> String {
    let mut prompt = if ascii_only {
        format!("{AGENT_SYSTEM_PROMPT} {AGENT_ASCII_ONLY_PROMPT_RULE}")
    } else {
        AGENT_SYSTEM_PROMPT.to_owned()
    };
    if let Some(extra) = custom_prompt.map(str::trim).filter(|text| !text.is_empty()) {
        prompt.push_str("\n\n");
        prompt.push_str(AGENT_CUSTOM_PROMPT_HEADER);
        prompt.push('\n');
        prompt.push_str(extra);
    }
    prompt
}

pub fn transliterate_to_ascii(input: &str) -> String {
    if input.is_ascii() {
        return input.to_owned();
    }
    let mut output = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            'ą' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' => output.push('a'),
            'Ą' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' => output.push('A'),
            'ć' | 'ç' | 'č' | 'ĉ' | 'ċ' => output.push('c'),
            'Ć' | 'Ç' | 'Č' | 'Ĉ' | 'Ċ' => output.push('C'),
            'ď' | 'đ' | 'ð' => output.push('d'),
            'Ď' | 'Đ' | 'Ð' => output.push('D'),
            'ę' | 'è' | 'é' | 'ê' | 'ë' | 'ě' | 'ē' | 'ė' => output.push('e'),
            'Ę' | 'È' | 'É' | 'Ê' | 'Ë' | 'Ě' | 'Ē' | 'Ė' => output.push('E'),
            'ğ' | 'ĝ' | 'ġ' | 'ģ' => output.push('g'),
            'Ğ' | 'Ĝ' | 'Ġ' | 'Ģ' => output.push('G'),
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => output.push('i'),
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' | 'Į' | 'İ' => output.push('I'),
            'ł' | 'ĺ' | 'ľ' => output.push('l'),
            'Ł' | 'Ĺ' | 'Ľ' => output.push('L'),
            'ń' | 'ñ' | 'ň' | 'ņ' => output.push('n'),
            'Ń' | 'Ñ' | 'Ň' | 'Ņ' => output.push('N'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => output.push('o'),
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => output.push('O'),
            'ř' | 'ŕ' | 'ŗ' => output.push('r'),
            'Ř' | 'Ŕ' | 'Ŗ' => output.push('R'),
            'ś' | 'š' | 'ş' | 'ș' | 'ŝ' => output.push('s'),
            'Ś' | 'Š' | 'Ş' | 'Ș' | 'Ŝ' => output.push('S'),
            'ť' | 'ţ' | 'ț' => output.push('t'),
            'Ť' | 'Ţ' | 'Ț' => output.push('T'),
            'ù' | 'ú' | 'û' | 'ü' | 'ů' | 'ū' | 'ű' | 'ų' => output.push('u'),
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ů' | 'Ū' | 'Ű' | 'Ų' => output.push('U'),
            'ý' | 'ÿ' | 'ŷ' => output.push('y'),
            'Ý' | 'Ÿ' | 'Ŷ' => output.push('Y'),
            'ź' | 'ż' | 'ž' => output.push('z'),
            'Ź' | 'Ż' | 'Ž' => output.push('Z'),
            'ß' => output.push_str("ss"),
            'ẞ' => output.push_str("SS"),
            'æ' => output.push_str("ae"),
            'Æ' => output.push_str("AE"),
            'œ' => output.push_str("oe"),
            'Œ' => output.push_str("OE"),
            'þ' => output.push_str("th"),
            'Þ' => output.push_str("TH"),
            '„' | '”' | '“' | '«' | '»' => output.push('"'),
            '‘' | '’' | '‚' => output.push('\''),
            '–' | '—' => output.push('-'),
            '…' => output.push_str("..."),
            '\u{00A0}' => output.push(' '),
            other => output.push(other),
        }
    }
    output
}

fn gcd_usize(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a
}

fn expand_leading_tabs(line: &str, tab_size: usize) -> (usize, &str) {
    let mut spaces = 0usize;
    let mut byte_idx = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => {
                spaces += 1;
                byte_idx += 1;
            }
            '\t' => {
                spaces += tab_size;
                byte_idx += 1;
            }
            _ => break,
        }
    }
    (spaces, &line[byte_idx..])
}

pub fn normalize_indentation(input: &str, target_tab_size: usize) -> String {
    let target = if target_tab_size >= TAB_SIZE_LARGE {
        TAB_SIZE_LARGE
    } else {
        TAB_SIZE
    };
    let parsed: Vec<(usize, &str)> = input
        .split('\n')
        .map(|line| expand_leading_tabs(line, target))
        .collect();

    let mut indent_gcd = 0usize;
    for &(spaces, rest) in &parsed {
        if spaces == 0 || rest.trim().is_empty() || rest.starts_with('*') {
            continue;
        }
        indent_gcd = if indent_gcd == 0 {
            spaces
        } else {
            gcd_usize(indent_gcd, spaces)
        };
    }

    let should_rescale = (indent_gcd == TAB_SIZE_LARGE && target == TAB_SIZE)
        || (indent_gcd == TAB_SIZE && target == TAB_SIZE_LARGE);

    let mut output = String::with_capacity(input.len());
    for (idx, &(spaces, rest)) in parsed.iter().enumerate() {
        if idx > 0 {
            output.push('\n');
        }
        if rest.is_empty() {
            continue;
        }
        let next_spaces = if should_rescale
            && spaces > 0
            && !rest.starts_with('*')
            && spaces.is_multiple_of(indent_gcd)
        {
            spaces * target / indent_gcd
        } else {
            spaces
        };
        for _ in 0..next_spaces {
            output.push(' ');
        }
        output.push_str(rest);
    }
    output
}

pub fn format_user_prompt(
    extracted: &ExtractedQuestion,
    language: LanguageId,
    tab_size: usize,
) -> String {
    let mut prompt = format!(
        "Language: {language:?}\nIndentation: {tab_size} spaces per indent level (use spaces, never tabs).\n\nTask:\n{}",
        extracted.question
    );
    if !extracted.scope_summary.is_empty() {
        prompt.push_str(
            "\n\nAlready declared at file scope (do NOT repeat, recreate, redeclare, or overwrite; reuse existing data directly):",
        );
        if !extracted.scope_summary.constants.is_empty() {
            prompt.push_str("\n- const (cannot redeclare or reassign): ");
            prompt.push_str(&extracted.scope_summary.constants.join(", "));
        }
        if !extracted.scope_summary.variables.is_empty() {
            prompt.push_str("\n- let/var (cannot redeclare): ");
            prompt.push_str(&extracted.scope_summary.variables.join(", "));
        }
        if !extracted.scope_summary.functions.is_empty() {
            prompt.push_str("\n- functions/classes (do NOT redefine): ");
            prompt.push_str(&extracted.scope_summary.functions.join(", "));
        }
    }
    if !extracted.context_before.trim().is_empty() {
        prompt.push_str("\n\nCode before cursor:\n");
        prompt.push_str(&extracted.context_before);
    }
    if !extracted.context_after.trim().is_empty() {
        prompt.push_str("\n\nCode after cursor:\n");
        prompt.push_str(&extracted.context_after);
    }
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markdown_fences_from_completion() {
        let json = r#"{"choices":[{"message":{"content":"```javascript\nlet x = 1;\nconsole.log(x);\n```"}}]}"#;
        assert_eq!(
            parse_completion_json(json),
            Ok("let x = 1;\nconsole.log(x);".to_owned())
        );
    }

    #[test]
    fn strips_thought_blocks_and_preserves_indentation() {
        let sample = "<thought>*   Language: Javascript\n    *   Task: Create a variable `temperatura`. If `temperatura <= 0`, print \"Mróz\", otherwise print \"Ciepło\".\n    *   Context: The code should follow `let liczba = 345;`.\n    *   Constraint: Respond ONLY with raw code, no markdown fences, no explanations.\n\n    ```javascript\n    let temperatura = -5;\n    if (temperatura <= 0) {\n        console.log(\"Mróz\");\n    } else {\n        console.log(\"Ciepło\");\n    }\n    ```\n\n    *   No explanations? Yes.</thought>let temperatura = -5;\nif (temperatura <= 0) {\n    console.log(\"Mróz\");\n} else {\n    console.log(\"Ciepło\");\n}";
        let expected = "let temperatura = -5;\nif (temperatura <= 0) {\n    console.log(\"Mróz\");\n} else {\n    console.log(\"Ciepło\");\n}";
        assert_eq!(strip_reasoning_blocks(sample), expected);

        let payload = serde_json::json!({
            "choices": [{ "message": { "content": sample } }]
        })
        .to_string();
        assert_eq!(parse_completion_json(&payload), Ok(expected.to_owned()));

        let unclosed = "let ok = true;\n<THINK>drafting extra notes";
        assert_eq!(strip_reasoning_blocks(unclosed), "let ok = true;");
    }

    #[test]
    fn format_user_prompt_includes_compact_scope_summary() {
        use crate::models::agent::FileScopeSummary;

        let extracted = ExtractedQuestion {
            question: "Policz sume liczb".to_owned(),
            context_before: "const produkty = [];".to_owned(),
            context_after: "console.log(produkty);".to_owned(),
            scope_summary: FileScopeSummary {
                constants: vec!["wyniki".to_owned()],
                variables: vec!["liczba".to_owned()],
                functions: vec!["suma".to_owned()],
            },
            start_line: 0,
            end_line: 1,
        };
        let prompt = format_user_prompt(&extracted, LanguageId::Javascript, TAB_SIZE);
        assert!(prompt.contains("Indentation: 2 spaces per indent level"));
        assert!(prompt.contains("const (cannot redeclare or reassign): wyniki"));
        assert!(prompt.contains("let/var (cannot redeclare): liczba"));
        assert!(prompt.contains("functions/classes (do NOT redefine): suma"));
        assert!(prompt.contains("Code before cursor:\nconst produkty = [];"));
        assert!(prompt.contains("Code after cursor:\nconsole.log(produkty);"));
    }

    #[test]
    fn normalizes_indentation_between_two_and_four_spaces_and_tabs() {
        let four_space = "fn main() {\n    if true {\n        println!(\"hi\");\n    }\n}";
        let expected_two = "fn main() {\n  if true {\n    println!(\"hi\");\n  }\n}";
        assert_eq!(normalize_indentation(four_space, TAB_SIZE), expected_two);
        assert_eq!(normalize_indentation(four_space, TAB_SIZE_LARGE), four_space);

        let two_space = "fn main() {\n  println!(\"hi\");\n}";
        let expected_four = "fn main() {\n    println!(\"hi\");\n}";
        assert_eq!(normalize_indentation(two_space, TAB_SIZE_LARGE), expected_four);
        assert_eq!(normalize_indentation(two_space, TAB_SIZE), two_space);

        let tabbed = "fn main() {\n\tprintln!(\"hi\");\n}";
        assert_eq!(
            normalize_indentation(tabbed, TAB_SIZE),
            "fn main() {\n  println!(\"hi\");\n}"
        );

        let with_jsdoc = "/*\n * note\n */\nfunction test() {\n    return 1;\n}";
        assert_eq!(
            normalize_indentation(with_jsdoc, TAB_SIZE),
            "/*\n * note\n */\nfunction test() {\n  return 1;\n}"
        );
    }

    #[test]
    fn builds_system_prompt_with_optional_ascii_and_custom_rules() {
        let normal = build_system_prompt(false, None);
        assert_eq!(normal, AGENT_SYSTEM_PROMPT);
        let blank_custom = build_system_prompt(false, Some("   \n  "));
        assert_eq!(blank_custom, AGENT_SYSTEM_PROMPT);
        let ascii = build_system_prompt(true, None);
        assert!(ascii.contains(AGENT_SYSTEM_PROMPT));
        assert!(ascii.contains(AGENT_ASCII_ONLY_PROMPT_RULE));
        let custom = build_system_prompt(true, Some("  Use beginner style  "));
        assert!(custom.contains(AGENT_ASCII_ONLY_PROMPT_RULE));
        assert!(custom.contains(AGENT_CUSTOM_PROMPT_HEADER));
        assert!(custom.ends_with("Use beginner style"));
    }

    #[test]
    fn transliterates_latin_diacritics_and_typographic_chars_to_ascii() {
        assert_eq!(
            transliterate_to_ascii("console.log(\"Zażółć gęślą jaźń\");"),
            "console.log(\"Zazolc gesla jazn\");"
        );
        assert_eq!(
            transliterate_to_ascii("Größe, Übung, Ärger, café, niño, čeština, sø, cœur"),
            "Grosse, Ubung, Arger, cafe, nino, cestina, so, coeur"
        );
        assert_eq!(
            transliterate_to_ascii("„Cześć” – to’s…\nplain ascii 123"),
            "\"Czesc\" - to's...\nplain ascii 123"
        );
    }
}
