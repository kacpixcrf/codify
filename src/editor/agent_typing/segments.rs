use crate::editor::pairs::comment_tokens;
use crate::models::editor::LanguageId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextZone {
    Code,
    Comment,
    StringLiteral,
    Whitespace,
}

pub fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

pub fn classify_zones(text: &str, language: LanguageId) -> Vec<TextZone> {
    let chars: Vec<char> = text.chars().collect();
    let mut zones = vec![TextZone::Code; chars.len()];
    let (line_comment, block_close_hint) = comment_tokens(language).unwrap_or(("", ""));
    let line_prefix: Vec<char> = if block_close_hint.is_empty() {
        line_comment.chars().collect()
    } else {
        Vec::new()
    };

    let mut i = 0usize;
    let mut in_line_comment = false;
    let mut in_block_comment_end: Option<&'static [char]> = None;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    while i < chars.len() {
        let ch = chars[i];

        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
                zones[i] = TextZone::Whitespace;
            } else {
                zones[i] = TextZone::Comment;
            }
            i += 1;
            continue;
        }

        if let Some(close_seq) = in_block_comment_end {
            zones[i] = TextZone::Comment;
            if matches_slice(&chars, i, close_seq) {
                for offset in 0..close_seq.len() {
                    if i + offset < zones.len() {
                        zones[i + offset] = TextZone::Comment;
                    }
                }
                i += close_seq.len();
                in_block_comment_end = None;
                continue;
            }
            i += 1;
            continue;
        }

        if let Some(q) = quote {
            zones[i] = TextZone::StringLiteral;
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            i += 1;
            continue;
        }

        if (!line_prefix.is_empty() && matches_slice(&chars, i, &line_prefix))
            || (language == LanguageId::Php && ch == '#')
        {
            in_line_comment = true;
            let prefix_len = if !line_prefix.is_empty() && matches_slice(&chars, i, &line_prefix) {
                line_prefix.len()
            } else {
                1
            };
            for offset in 0..prefix_len {
                if i + offset < zones.len() {
                    zones[i + offset] = TextZone::Comment;
                }
            }
            i += prefix_len;
            continue;
        }

        if matches_slice(&chars, i, &['/', '*'])
            && !matches!(language, LanguageId::Plain | LanguageId::Python)
        {
            in_block_comment_end = Some(&['*', '/']);
            zones[i] = TextZone::Comment;
            if i + 1 < zones.len() {
                zones[i + 1] = TextZone::Comment;
            }
            i += 2;
            continue;
        }

        if matches_slice(&chars, i, &['<', '!', '-', '-'])
            && matches!(
                language,
                LanguageId::Html | LanguageId::Xml | LanguageId::Svg | LanguageId::Markdown
            )
        {
            in_block_comment_end = Some(&['-', '-', '>']);
            for offset in 0..4 {
                if i + offset < zones.len() {
                    zones[i + offset] = TextZone::Comment;
                }
            }
            i += 4;
            continue;
        }

        if ch == '"' || ch == '\'' || ch == '`' {
            let allow_single = !(ch == '\''
                && matches!(
                    language,
                    LanguageId::Rust
                        | LanguageId::Plain
                        | LanguageId::Markdown
                        | LanguageId::Json
                        | LanguageId::Gitignore
                ));
            if ch != '\'' || allow_single {
                quote = Some(ch);
                zones[i] = TextZone::StringLiteral;
                i += 1;
                continue;
            }
        }

        if ch.is_whitespace() {
            zones[i] = TextZone::Whitespace;
        } else {
            zones[i] = TextZone::Code;
        }
        i += 1;
    }

    zones
}

fn matches_slice(chars: &[char], idx: usize, pattern: &[char]) -> bool {
    if idx + pattern.len() > chars.len() {
        return false;
    }
    chars[idx..idx + pattern.len()] == *pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_code_comments_and_strings() {
        let sample = "let s = \"hi\"; // note\nconst x = 1;";
        let zones = classify_zones(sample, LanguageId::Javascript);
        let s_idx = sample.chars().position(|c| c == 'h').unwrap_or(0);
        let c_idx = sample.chars().position(|c| c == 'n').unwrap_or(0);
        let k_idx = sample.chars().position(|c| c == 'x').unwrap_or(0);
        assert_eq!(zones[s_idx], TextZone::StringLiteral);
        assert_eq!(zones[c_idx], TextZone::Comment);
        assert_eq!(zones[k_idx], TextZone::Code);
    }

    #[test]
    fn classifies_php_hash_comments() {
        let sample = "<?php\n# komentarz\n$x = 1; // koniec";
        let zones = classify_zones(sample, LanguageId::Php);
        let hash_idx = sample.chars().position(|c| c == '#').unwrap_or(0);
        let comment_idx = sample.chars().position(|c| c == 'k').unwrap_or(0);
        let var_idx = sample.chars().position(|c| c == '$').unwrap_or(0);
        let slash_comment_idx = sample.chars().position(|c| c == 'e').unwrap_or(0);
        assert_eq!(zones[hash_idx], TextZone::Comment);
        assert_eq!(zones[comment_idx], TextZone::Comment);
        assert_eq!(zones[var_idx], TextZone::Code);
        assert_eq!(zones[slash_comment_idx], TextZone::Comment);
    }
}
