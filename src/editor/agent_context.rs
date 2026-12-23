use crate::constants::agent::{
    AGENT_MAX_CONTEXT_LINES, AGENT_MAX_QUESTION_LINES, AGENT_MAX_QUESTION_SCAN_LINES,
};
use crate::editor::agent_symbols::collect_file_scope_summary;
use crate::editor::buffer::EditorBuffer;
use crate::editor::pairs::comment_tokens;
use crate::models::agent::ExtractedQuestion;
use crate::models::editor::LanguageId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LineRange {
    start: usize,
    end: usize,
}

pub fn extract_nearby_question(
    buffer: &EditorBuffer,
    language: LanguageId,
) -> Option<ExtractedQuestion> {
    let line_count = buffer.line_count();
    if line_count == 0 {
        return None;
    }
    let (cursor_line, _) = buffer.cursor_line_col();
    let clamped_line = cursor_line.min(line_count.saturating_sub(1));

    let blocks = collect_comment_blocks(buffer, language);
    if blocks.is_empty() {
        return None;
    }

    let chosen = pick_nearest_block(&blocks, clamped_line)?;
    let question = clean_comment_block(buffer, chosen, language);
    if question.trim().is_empty() {
        return None;
    }

    let insert_char = resolve_agent_insert_char(buffer, chosen.start, chosen.end, language);
    let (insert_line, _) = buffer.char_to_line_col(insert_char);

    let ctx_before_start = insert_line.saturating_sub(AGENT_MAX_CONTEXT_LINES);
    let ctx_before_end = (insert_line + 1).min(line_count);
    let context_before = join_lines_excluding(buffer, ctx_before_start, ctx_before_end, chosen);

    let ctx_after_start = (insert_line + 1).min(line_count);
    let ctx_after_end = (ctx_after_start + AGENT_MAX_CONTEXT_LINES).min(line_count);
    let context_after = join_lines_excluding(buffer, ctx_after_start, ctx_after_end, chosen);

    let scope_summary = collect_file_scope_summary(buffer, language);

    Some(ExtractedQuestion {
        question,
        context_before,
        context_after,
        scope_summary,
        start_line: chosen.start,
        end_line: chosen.end,
    })
}

pub fn resolve_agent_insert_char(
    buffer: &EditorBuffer,
    start_line: usize,
    end_line: usize,
    language: LanguageId,
) -> usize {
    let line_count = buffer.line_count();
    if line_count == 0 {
        return 0;
    }
    let last_line = line_count - 1;
    let clamped_start = start_line.min(last_line);
    let clamped_end = end_line.clamp(clamped_start, last_line);
    let cursor = buffer.cursor_char().min(buffer.len_chars());
    let (cursor_line, col) = buffer.char_to_line_col(cursor);

    if cursor_line >= clamped_start && cursor_line <= clamped_end {
        let target_line = skip_trailing_starter_data(buffer, clamped_end, language);
        return buffer.line_col_to_char(target_line, usize::MAX);
    }

    adjust_mid_line_cursor(buffer, cursor, cursor_line, col)
}

pub fn resolve_fallback_insert_char(buffer: &EditorBuffer, language: LanguageId) -> usize {
    let line_count = buffer.line_count();
    if line_count == 0 {
        return 0;
    }
    let cursor = buffer.cursor_char().min(buffer.len_chars());
    let (cursor_line, col) = buffer.char_to_line_col(cursor);
    let blocks = collect_comment_blocks(buffer, language);
    if let Some(inside) = blocks
        .into_iter()
        .find(|range| cursor_line >= range.start && cursor_line <= range.end)
    {
        let target_line = skip_trailing_starter_data(buffer, inside.end, language);
        return buffer.line_col_to_char(target_line, usize::MAX);
    }

    adjust_mid_line_cursor(buffer, cursor, cursor_line, col)
}

fn skip_trailing_starter_data(
    buffer: &EditorBuffer,
    comment_end_line: usize,
    language: LanguageId,
) -> usize {
    let line_count = buffer.line_count();
    let mut last_line = comment_end_line;
    let mut scan = comment_end_line + 1;
    let mut blank_gap = 0usize;

    while scan < line_count && scan - comment_end_line <= AGENT_MAX_QUESTION_SCAN_LINES {
        let line = buffer.line_text(scan);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_gap += 1;
            if blank_gap > 1 {
                break;
            }
            scan += 1;
            continue;
        }
        blank_gap = 0;

        if line.starts_with(' ') || line.starts_with('\t') {
            break;
        }
        if is_comment_line(trimmed, language) {
            break;
        }
        if !is_starter_data_decl_start(trimmed, language) {
            break;
        }
        let Some(decl_end) = find_statement_end_line(buffer, scan, language) else {
            break;
        };
        last_line = decl_end;
        scan = decl_end + 1;
    }

    last_line
}

fn is_comment_line(trimmed: &str, language: LanguageId) -> bool {
    if let Some((open, _)) = block_delimiters(language)
        && trimmed.starts_with(open)
    {
        return true;
    }
    comment_tokens(language)
        .filter(|(_, suffix)| suffix.is_empty())
        .is_some_and(|(prefix, _)| trimmed.starts_with(prefix))
}

fn is_starter_data_decl_start(trimmed: &str, language: LanguageId) -> bool {
    let rhs = match language {
        LanguageId::Javascript
        | LanguageId::Jsx
        | LanguageId::Typescript
        | LanguageId::Tsx => strip_prefix_any(trimmed, &["const ", "let ", "var "])
            .and_then(extract_assignment_rhs),
        LanguageId::Rust => strip_prefix_any(trimmed, &["let mut ", "let ", "const ", "static "])
            .and_then(extract_assignment_rhs),
        LanguageId::Python => extract_python_assignment_rhs(trimmed),
        LanguageId::Php => {
            trimmed.starts_with('$').then(|| extract_assignment_rhs(trimmed)).flatten()
        }
        LanguageId::Go => strip_prefix_any(trimmed, &["var ", "const "])
            .and_then(extract_assignment_rhs)
            .or_else(|| trimmed.split_once(":=").map(|(_, rhs)| rhs.trim_start())),
        LanguageId::C
        | LanguageId::Cpp
        | LanguageId::Java
        | LanguageId::CSharp => {
            extract_assignment_rhs(trimmed).filter(|_| !trimmed.contains('(') || trimmed.find('=').unwrap_or(usize::MAX) < trimmed.find('(').unwrap_or(usize::MAX))
        }
        _ => None,
    };

    rhs.is_some_and(is_data_initializer_rhs)
}

fn strip_prefix_any<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|prefix| text.strip_prefix(prefix))
}

fn extract_assignment_rhs(stmt: &str) -> Option<&str> {
    let mut depth = 0usize;
    let bytes = stmt.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b'=' if depth == 0 => {
                let prev = idx.checked_sub(1).and_then(|i| bytes.get(i)).copied();
                let next = bytes.get(idx + 1).copied();
                if matches!(prev, Some(b'=' | b'!' | b'<' | b'>'))
                    || matches!(next, Some(b'=' | b'>'))
                {
                    continue;
                }
                return Some(stmt[idx + 1..].trim_start());
            }
            _ => {}
        }
    }
    None
}

fn extract_python_assignment_rhs(trimmed: &str) -> Option<&str> {
    const BLOCKED: &[&str] = &[
        "def ",
        "async def ",
        "class ",
        "if ",
        "elif ",
        "for ",
        "while ",
        "with ",
        "return ",
        "import ",
        "from ",
    ];
    if BLOCKED.iter().any(|kw| trimmed.starts_with(kw)) {
        return None;
    }
    let rhs = extract_assignment_rhs(trimmed)?;
    let lhs = trimmed[..trimmed.len() - rhs.len()]
        .trim_end()
        .strip_suffix('=')?
        .trim();
    if lhs.is_empty() || lhs.contains('(') || lhs.contains('.') {
        return None;
    }
    Some(rhs)
}

fn is_data_initializer_rhs(rhs: &str) -> bool {
    if rhs.is_empty() {
        return false;
    }
    let first = rhs.chars().next().unwrap_or('\0');
    if matches!(first, '[' | '{' | '"' | '\'' | '`' | '-' | '+') || first.is_ascii_digit() {
        return true;
    }
    if first == '(' && has_top_level_arrow(rhs) {
        return false;
    }
    if first == '(' {
        return !rhs.starts_with("()");
    }
    const LITERAL_PREFIXES: &[&str] = &[
        "true",
        "false",
        "null",
        "undefined",
        "True",
        "False",
        "None",
        "vec![",
        "new Map",
        "new Set",
        "new Array",
        "array(",
    ];
    LITERAL_PREFIXES.iter().any(|prefix| {
        if let Some(rest) = rhs.strip_prefix(prefix) {
            if prefix.ends_with('[') || prefix.ends_with('(') {
                true
            } else {
                rest.is_empty()
                    || !rest
                        .chars()
                        .next()
                        .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            }
        } else {
            false
        }
    })
}

fn has_top_level_arrow(text: &str) -> bool {
    let mut depth = 0usize;
    let mut in_string: Option<char> = None;
    let mut escaped = false;
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        let ch = chars[i];
        if let Some(q) = in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_string = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' | '`' => in_string = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '=' if depth == 0 && chars.get(i + 1) == Some(&'>') => return true,
            _ => {}
        }
    }
    false
}

fn find_statement_end_line(
    buffer: &EditorBuffer,
    start_line: usize,
    language: LanguageId,
) -> Option<usize> {
    let line_count = buffer.line_count();
    let max_end = (start_line + AGENT_MAX_QUESTION_LINES).min(line_count);
    let mut depth = 0usize;
    let mut in_block_comment = false;
    let mut in_string: Option<char> = None;
    let mut escaped = false;
    let uses_semicolon = !matches!(language, LanguageId::Python | LanguageId::Go);

    for line_idx in start_line..max_end {
        let raw = buffer.line_text(line_idx);
        let chars: Vec<char> = raw.chars().collect();
        let mut i = 0usize;
        let mut saw_semicolon_at_zero = false;
        let mut last_code_char = None;

        while i < chars.len() {
            let ch = chars[i];
            let next = chars.get(i + 1).copied();

            if in_block_comment {
                if ch == '*' && next == Some('/') {
                    in_block_comment = false;
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }

            if let Some(q) = in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == q {
                    in_string = None;
                }
                last_code_char = Some(ch);
                i += 1;
                continue;
            }

            if language == LanguageId::Python && ch == '#' {
                break;
            }
            if ch == '/' && next == Some('/') {
                break;
            }
            if ch == '/' && next == Some('*') {
                in_block_comment = true;
                i += 2;
                continue;
            }
            if matches!(ch, '"' | '\'' | '`') {
                in_string = Some(ch);
                last_code_char = Some(ch);
                i += 1;
                continue;
            }

            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                ';' if depth == 0 => saw_semicolon_at_zero = true,
                _ => {}
            }
            if !ch.is_whitespace() {
                last_code_char = Some(ch);
            }
            i += 1;
        }

        if in_block_comment || in_string.is_some() {
            continue;
        }
        if depth == 0 && (saw_semicolon_at_zero || !uses_semicolon || last_code_char != Some('=')) {
            if uses_semicolon && !saw_semicolon_at_zero && last_code_char == Some(',') {
                continue;
            }
            return Some(line_idx);
        }
    }

    None
}

fn adjust_mid_line_cursor(
    buffer: &EditorBuffer,
    cursor: usize,
    cursor_line: usize,
    col: usize,
) -> usize {
    let line_text = buffer.line_text(cursor_line);
    let prefix: String = line_text.chars().take(col).collect();
    let suffix: String = line_text.chars().skip(col).collect();
    let suffix_trimmed = suffix.trim_start();
    if suffix_trimmed.is_empty() {
        return cursor;
    }
    if is_inside_inline_pair(prefix.trim_end(), suffix_trimmed) {
        return cursor;
    }
    buffer.line_col_to_char(cursor_line, usize::MAX)
}

fn is_inside_inline_pair(prefix_trimmed: &str, suffix_trimmed: &str) -> bool {
    matches!(
        (prefix_trimmed.chars().last(), suffix_trimmed.chars().next()),
        (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')'))
    )
}

pub fn prepare_insertion_text(buffer: &EditorBuffer, insert_char: usize, answer: &str) -> String {
    let trimmed = answer.trim_matches('\n');
    if trimmed.is_empty() {
        return String::new();
    }
    let clamped = insert_char.min(buffer.len_chars());
    let (line_idx, col) = buffer.char_to_line_col(clamped);
    let line = buffer.line_text(line_idx);
    let prefix: String = line.chars().take(col).collect();
    let suffix: String = line.chars().skip(col).collect();

    let mut out = String::new();
    if !prefix.trim().is_empty() {
        out.push('\n');
    }
    out.push_str(trimmed);
    if !suffix.trim().is_empty() {
        out.push('\n');
    }
    out
}

fn pick_nearest_block(blocks: &[LineRange], cursor_line: usize) -> Option<LineRange> {
    if let Some(&inside) = blocks
        .iter()
        .find(|range| cursor_line >= range.start && cursor_line <= range.end)
    {
        return Some(inside);
    }

    let above = blocks
        .iter()
        .copied()
        .filter(|range| range.end < cursor_line)
        .filter(|range| cursor_line - range.end <= AGENT_MAX_QUESTION_SCAN_LINES)
        .max_by_key(|range| range.end);
    if above.is_some() {
        return above;
    }

    blocks
        .iter()
        .copied()
        .filter(|range| range.start > cursor_line)
        .filter(|range| range.start - cursor_line <= AGENT_MAX_QUESTION_SCAN_LINES)
        .min_by_key(|range| range.start)
}

fn block_delimiters(language: LanguageId) -> Option<(&'static str, &'static str)> {
    match language {
        LanguageId::Html
        | LanguageId::Xml
        | LanguageId::Svg
        | LanguageId::Vue
        | LanguageId::Svelte
        | LanguageId::Markdown => Some(("<!--", "-->")),
        LanguageId::Javascript
        | LanguageId::Jsx
        | LanguageId::Typescript
        | LanguageId::Tsx
        | LanguageId::Jsonc
        | LanguageId::Css
        | LanguageId::Scss
        | LanguageId::Less
        | LanguageId::Stylus
        | LanguageId::Rust
        | LanguageId::C
        | LanguageId::Cpp
        | LanguageId::ObjectiveC
        | LanguageId::Php
        | LanguageId::Sql
        | LanguageId::Go
        | LanguageId::Java
        | LanguageId::Kotlin
        | LanguageId::Swift
        | LanguageId::Dart
        | LanguageId::CSharp
        | LanguageId::Groovy
        | LanguageId::Scala
        | LanguageId::ActionScript
        | LanguageId::Solidity
        | LanguageId::Glsl
        | LanguageId::Wgsl
        | LanguageId::Zig
        | LanguageId::Protobuf
        | LanguageId::Typst
        | LanguageId::Dot
        | LanguageId::Terraform => Some(("/*", "*/")),
        LanguageId::Ocaml | LanguageId::FSharp => Some(("(*", "*)")),
        _ => None,
    }
}

fn collect_comment_blocks(buffer: &EditorBuffer, language: LanguageId) -> Vec<LineRange> {
    let line_count = buffer.line_count();
    let block_delim = block_delimiters(language);
    let line_prefix = comment_tokens(language)
        .filter(|(_, suffix)| suffix.is_empty())
        .map(|(prefix, _)| prefix);

    let mut blocks = Vec::new();
    let mut line_idx = 0usize;

    while line_idx < line_count {
        let text = buffer.line_text(line_idx);
        let trimmed = text.trim();

        if let Some((open, close)) = block_delim
            && trimmed.starts_with(open)
        {
            let start = line_idx;
            let mut end = line_idx;
            let after_open = &trimmed[open.len()..];
            if !after_open.contains(close) {
                while end + 1 < line_count && end - start + 1 < AGENT_MAX_QUESTION_LINES {
                    end += 1;
                    if buffer.line_text(end).contains(close) {
                        break;
                    }
                }
            }
            blocks.push(LineRange { start, end });
            line_idx = end + 1;
            continue;
        }

        if let Some(prefix) = line_prefix
            && trimmed.starts_with(prefix)
        {
            let start = line_idx;
            let mut end = line_idx;
            while end + 1 < line_count && end - start + 1 < AGENT_MAX_QUESTION_LINES {
                let next_trimmed = buffer.line_text(end + 1);
                if next_trimmed.trim().starts_with(prefix) {
                    end += 1;
                } else {
                    break;
                }
            }
            blocks.push(LineRange { start, end });
            line_idx = end + 1;
            continue;
        }

        line_idx += 1;
    }

    blocks
}

fn clean_comment_block(buffer: &EditorBuffer, range: LineRange, language: LanguageId) -> String {
    let block_delim = block_delimiters(language);
    let line_prefix = comment_tokens(language)
        .filter(|(_, suffix)| suffix.is_empty())
        .map(|(prefix, _)| prefix);

    let mut lines = Vec::new();
    for line_idx in range.start..=range.end {
        let raw = buffer.line_text(line_idx);
        let mut s = raw.trim();

        if line_idx == range.start
            && let Some((open, _)) = block_delim
            && let Some(stripped) = s.strip_prefix(open)
        {
            s = stripped;
        }

        if line_idx == range.end
            && let Some((_, close)) = block_delim
            && let Some(stripped) = s.strip_suffix(close)
        {
            s = stripped;
        }

        if let Some(prefix) = line_prefix
            && let Some(stripped) = s.strip_prefix(prefix)
        {
            s = stripped;
        } else if block_delim == Some(("/*", "*/"))
            && line_idx != range.start
            && let Some(stripped) = s.strip_prefix('*')
        {
            s = stripped;
        }

        lines.push(s.trim().to_owned());
    }

    while lines.first().is_some_and(String::is_empty) {
        lines.remove(0);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

fn join_lines_excluding(
    buffer: &EditorBuffer,
    start: usize,
    end: usize,
    excluded: LineRange,
) -> String {
    if start >= end {
        return String::new();
    }
    let mut out = String::new();
    let mut line_buf = String::new();
    for idx in start..end {
        if idx >= excluded.start && idx <= excluded.end {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        buffer.append_line_text_to(idx, &mut line_buf);
        out.push_str(&line_buf);
    }
    out.trim_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_JS: &str = r#"/*
  ZADANIE 1: Zmienne i operatory
  Stwórz zmienną `pensja = 4000` oraz `premia = 500`.
  Oblicz łączną wypłatę i zapisz w `wyplata`.
  Wypisz wynik w console.log().
*/

let pensja = 4000;
let premia = 500;

/*
  ZADANIE 2: Instrukcja warunkowa if / else
  Stwórz zmienną `temperatura` (np. -5 albo 20).
  - Jeśli temperatura <= 0, wypisz "Mróz"
  - W przeciwnym razie wypisz "Ciepło"
*/

console.log("to mialem dobrze to zostawmy");

/*
  ZADANIE 4: Podzielność (%)
  Stwórz zmienną `liczba`.
*/
let liczba = 345;"#;

    #[test]
    fn extracts_closest_block_comment_above_cursor() {
        let mut buffer = EditorBuffer::from_raw_text(SAMPLE_JS);
        let pos = buffer.line_col_to_char(17, 0);
        buffer.set_cursor(pos, false);

        let extracted = extract_nearby_question(&buffer, LanguageId::Javascript);
        assert!(extracted.is_some());
        if let Some(q) = extracted {
            assert!(q.question.contains("ZADANIE 2"));
            assert!(q.question.contains("temperatura"));
            assert!(!q.question.contains("/*"));
            assert!(!q.question.contains("*/"));
            assert_eq!(q.start_line, 10);
            assert_eq!(q.end_line, 15);
        }
    }

    #[test]
    fn extracts_block_comment_when_cursor_is_inside_it() {
        let mut buffer = EditorBuffer::from_raw_text(SAMPLE_JS);
        let pos = buffer.line_col_to_char(2, 4);
        buffer.set_cursor(pos, false);

        let extracted = extract_nearby_question(&buffer, LanguageId::Javascript);
        assert!(extracted.is_some());
        if let Some(q) = extracted {
            assert!(q.question.contains("ZADANIE 1"));
            assert!(q.question.contains("wyplata"));
        }
    }

    #[test]
    fn extracts_consecutive_line_comments_in_python_and_js() {
        let mut py = EditorBuffer::from_raw_text("# Napisz funkcje dodaj\n# Zwroc a + b\n\n");
        let pos = py.line_col_to_char(3, 0);
        py.set_cursor(pos, false);

        let extracted = extract_nearby_question(&py, LanguageId::Python);
        assert!(extracted.is_some());
        if let Some(q) = extracted {
            assert_eq!(q.question, "Napisz funkcje dodaj\nZwroc a + b");
        }
    }

    #[test]
    fn prepares_insertion_with_clean_newlines() {
        let buffer = EditorBuffer::from_raw_text("/* task */\n\n");
        let on_blank = prepare_insertion_text(&buffer, 11, "let x = 1;");
        assert_eq!(on_blank, "let x = 1;");

        let after_comment = prepare_insertion_text(&buffer, 10, "let x = 1;");
        assert_eq!(after_comment, "\nlet x = 1;");

        let inline_buffer = EditorBuffer::from_raw_text("/* task */let y = 2;");
        let between_code = prepare_insertion_text(&inline_buffer, 10, "let x = 1;");
        assert_eq!(between_code, "\nlet x = 1;\n");
    }

    #[test]
    fn resolves_insert_position_outside_comment_and_mid_line() {
        let source = "/*\n  zadanie\n*/\n\nconst produkty = [\n  { nazwa: \"Myszka\" },\n];\n\n";
        let mut buffer = EditorBuffer::from_raw_text(source);

        let inside_comment = buffer.line_col_to_char(1, 5);
        buffer.set_cursor(inside_comment, false);
        let extracted = extract_nearby_question(&buffer, LanguageId::Javascript);
        assert!(extracted.is_some());
        if let Some(q) = extracted {
            let resolved =
                resolve_agent_insert_char(&buffer, q.start_line, q.end_line, LanguageId::Javascript);
            assert_eq!(resolved, buffer.line_col_to_char(6, 2));
            assert_eq!(
                prepare_insertion_text(&buffer, resolved, "let x = 1;"),
                "\nlet x = 1;"
            );
            assert!(q.context_before.contains("const produkty"));
            assert!(q.context_after.trim().is_empty());
        }

        let mid_line = buffer.line_col_to_char(4, 3);
        buffer.set_cursor(mid_line, false);
        let resolved_mid = resolve_agent_insert_char(&buffer, 0, 2, LanguageId::Javascript);
        assert_eq!(resolved_mid, buffer.line_col_to_char(4, usize::MAX));

        let below_array = buffer.line_col_to_char(7, 0);
        buffer.set_cursor(below_array, false);
        let extracted_below = extract_nearby_question(&buffer, LanguageId::Javascript);
        assert!(extracted_below.is_some());
        if let Some(q) = extracted_below {
            let resolved_below =
                resolve_agent_insert_char(&buffer, q.start_line, q.end_line, LanguageId::Javascript);
            assert_eq!(resolved_below, below_array);
            assert!(q.context_before.contains("const produkty"));
            assert!(!q.context_before.contains("zadanie"));
            assert!(q.context_after.trim().is_empty());
        }
    }

    #[test]
    fn skips_multiple_starter_declarations_but_not_next_task_or_functions() {
        let mut buffer = EditorBuffer::from_raw_text(SAMPLE_JS);

        let inside_task_1 = buffer.line_col_to_char(1, 4);
        buffer.set_cursor(inside_task_1, false);
        let task_1 = extract_nearby_question(&buffer, LanguageId::Javascript);
        assert!(task_1.is_some());
        if let Some(q) = task_1 {
            let resolved =
                resolve_agent_insert_char(&buffer, q.start_line, q.end_line, LanguageId::Javascript);
            assert_eq!(resolved, buffer.line_col_to_char(8, usize::MAX));
            assert!(q.context_before.contains("let premia = 500;"));
            assert!(q.context_after.contains("ZADANIE 2"));
        }

        let inside_task_2 = buffer.line_col_to_char(11, 4);
        buffer.set_cursor(inside_task_2, false);
        let task_2 = extract_nearby_question(&buffer, LanguageId::Javascript);
        assert!(task_2.is_some());
        if let Some(q) = task_2 {
            let resolved =
                resolve_agent_insert_char(&buffer, q.start_line, q.end_line, LanguageId::Javascript);
            assert_eq!(resolved, buffer.line_col_to_char(q.end_line, usize::MAX));
        }

        let with_fn = "/* task */\nconst produkty = [\n  { a: 1 },\n];\n\nconst fn = (x) => x + 1;\n";
        let mut fn_buf = EditorBuffer::from_raw_text(with_fn);
        fn_buf.set_cursor(2, false);
        assert_eq!(
            resolve_agent_insert_char(&fn_buf, 0, 0, LanguageId::Javascript),
            fn_buf.line_col_to_char(3, usize::MAX)
        );
    }

    #[test]
    fn skips_python_and_rust_starter_data_and_ignores_unclosed_blocks() {
        let py = "# policz sume\nliczby = [\n  1,\n  2,\n]\nprint(liczby)\n";
        let mut py_buf = EditorBuffer::from_raw_text(py);
        py_buf.set_cursor(2, false);
        assert_eq!(
            resolve_agent_insert_char(&py_buf, 0, 0, LanguageId::Python),
            py_buf.line_col_to_char(4, usize::MAX)
        );

        let rs = "// policz sume\nlet liczby = vec![1, 2, 3];\nprintln!(\"ok\");\n";
        let mut rs_buf = EditorBuffer::from_raw_text(rs);
        rs_buf.set_cursor(2, false);
        assert_eq!(
            resolve_agent_insert_char(&rs_buf, 0, 0, LanguageId::Rust),
            rs_buf.line_col_to_char(1, usize::MAX)
        );

        let broken = "/* task */\nconst dane = [\n  1,\n  2\n";
        let mut broken_buf = EditorBuffer::from_raw_text(broken);
        broken_buf.set_cursor(2, false);
        assert_eq!(
            resolve_agent_insert_char(&broken_buf, 0, 0, LanguageId::Javascript),
            broken_buf.line_col_to_char(0, usize::MAX)
        );
    }

    #[test]
    fn keeps_cursor_inside_empty_inline_braces_and_moves_out_of_comments() {
        let mut buffer = EditorBuffer::from_raw_text("function test() {  }\n// pytanie tutaj");
        let inside_braces = buffer.line_col_to_char(0, 18);
        buffer.set_cursor(inside_braces, false);
        assert_eq!(
            resolve_fallback_insert_char(&buffer, LanguageId::Javascript),
            inside_braces
        );

        let inside_line_comment = buffer.line_col_to_char(1, 5);
        buffer.set_cursor(inside_line_comment, false);
        assert_eq!(
            resolve_fallback_insert_char(&buffer, LanguageId::Javascript),
            buffer.line_col_to_char(1, usize::MAX)
        );
    }
}
