use std::collections::HashSet;

use crate::constants::agent::AGENT_MAX_DECLARED_SYMBOLS;
use crate::editor::buffer::EditorBuffer;
use crate::models::agent::FileScopeSummary;
use crate::models::editor::LanguageId;

pub fn collect_file_scope_summary(
    buffer: &EditorBuffer,
    language: LanguageId,
) -> FileScopeSummary {
    let line_count = buffer.line_count();
    if line_count == 0 {
        return FileScopeSummary::default();
    }

    match language {
        LanguageId::Python => collect_python_symbols(buffer),
        LanguageId::Javascript
        | LanguageId::Jsx
        | LanguageId::Typescript
        | LanguageId::Tsx
        | LanguageId::Rust
        | LanguageId::C
        | LanguageId::Cpp
        | LanguageId::Php
        | LanguageId::Go
        | LanguageId::Java
        | LanguageId::CSharp => collect_brace_symbols(buffer, language),
        _ => FileScopeSummary::default(),
    }
}

struct SymbolCollector {
    summary: FileScopeSummary,
    seen: HashSet<String>,
    total: usize,
}

impl SymbolCollector {
    fn new() -> Self {
        Self {
            summary: FileScopeSummary::default(),
            seen: HashSet::new(),
            total: 0,
        }
    }

    fn is_full(&self) -> bool {
        self.total >= AGENT_MAX_DECLARED_SYMBOLS
    }

    fn push_const(&mut self, name: &str) {
        if self.insert_unique(name) {
            self.summary.constants.push(name.to_owned());
        }
    }

    fn push_var(&mut self, name: &str) {
        if self.insert_unique(name) {
            self.summary.variables.push(name.to_owned());
        }
    }

    fn push_func(&mut self, name: &str) {
        if self.insert_unique(name) {
            self.summary.functions.push(name.to_owned());
        }
    }

    fn insert_unique(&mut self, name: &str) -> bool {
        if self.is_full() || !is_valid_ident(name) || is_ignored_keyword(name) {
            return false;
        }
        if self.seen.insert(name.to_owned()) {
            self.total += 1;
            true
        } else {
            false
        }
    }
}

fn collect_python_symbols(buffer: &EditorBuffer) -> FileScopeSummary {
    let mut collector = SymbolCollector::new();
    for line_idx in 0..buffer.line_count() {
        if collector.is_full() {
            break;
        }
        let raw = buffer.line_text(line_idx);
        if raw.starts_with(' ') || raw.starts_with('\t') {
            continue;
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("async def ")
            .or_else(|| trimmed.strip_prefix("def "))
            .or_else(|| trimmed.strip_prefix("class "))
        {
            if let Some(name) = take_leading_ident(rest.trim_start()) {
                collector.push_func(name);
            }
            continue;
        }
        if let Some(eq_idx) = trimmed.find('=') {
            let before = &trimmed[..eq_idx];
            let after = trimmed[eq_idx + 1..].trim_start();
            if before.ends_with(['!', '<', '>', '=']) || after.starts_with('=') {
                continue;
            }
            let lhs = before.trim();
            let lhs = lhs.split(':').next().unwrap_or(lhs).trim();
            for part in lhs.split(',') {
                let candidate = part.trim().trim_matches(['(', ')', '[', ']']).trim();
                if let Some(name) = take_leading_ident(candidate)
                    && name.len() == candidate.len()
                {
                    collector.push_var(name);
                }
            }
        }
    }
    collector.summary
}

fn collect_brace_symbols(buffer: &EditorBuffer, language: LanguageId) -> FileScopeSummary {
    let mut collector = SymbolCollector::new();
    let mut in_block_comment = false;
    let mut in_string: Option<char> = None;
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut statement = String::new();
    let mut statement_is_top = true;
    let mut in_pattern_brace = false;

    for line_idx in 0..buffer.line_count() {
        if collector.is_full() {
            break;
        }
        let raw = buffer.line_text(line_idx);
        let chars: Vec<char> = raw.chars().collect();
        let mut i = 0usize;
        let mut escaped = false;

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

            if let Some(quote) = in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == quote {
                    in_string = None;
                }
                i += 1;
                continue;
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
                if statement_is_top {
                    statement.push(' ');
                }
                i += 1;
                continue;
            }

            match ch {
                '(' => {
                    if statement_is_top && paren_depth == 0 {
                        statement.push('(');
                    }
                    paren_depth += 1;
                }
                ')' => {
                    paren_depth = paren_depth.saturating_sub(1);
                    if statement_is_top && paren_depth == 0 {
                        statement.push(')');
                    }
                }
                '{' => {
                    if brace_depth == 0 && paren_depth == 0 {
                        let flushed = statement.trim();
                        if is_destructuring_open(flushed) {
                            in_pattern_brace = true;
                            statement.push('{');
                        } else {
                            if !flushed.is_empty() {
                                parse_top_level_statement(flushed, language, &mut collector);
                            }
                            statement.clear();
                            statement_is_top = false;
                        }
                    } else if in_pattern_brace {
                        statement.push('{');
                    }
                    brace_depth += 1;
                }
                '}' => {
                    brace_depth = brace_depth.saturating_sub(1);
                    if in_pattern_brace {
                        statement.push('}');
                        if brace_depth == 0 {
                            in_pattern_brace = false;
                        }
                    } else if brace_depth == 0 && paren_depth == 0 {
                        statement.clear();
                        statement_is_top = true;
                    }
                }
                ';' => {
                    if brace_depth == 0 && paren_depth == 0 {
                        parse_top_level_statement(statement.trim(), language, &mut collector);
                        statement.clear();
                        statement_is_top = true;
                    }
                }
                _ => {
                    if (brace_depth == 0 && paren_depth == 0 && statement_is_top)
                        || in_pattern_brace
                    {
                        statement.push(ch);
                    }
                }
            }
            i += 1;
        }

        if brace_depth == 0 && paren_depth == 0 && statement_is_top {
            let trimmed = statement.trim();
            if !trimmed.is_empty() && !trimmed.ends_with([',', '=', '+', '-', '*', '/', '?', ':']) {
                parse_top_level_statement(trimmed, language, &mut collector);
                statement.clear();
            } else {
                statement.push(' ');
            }
        }
    }

    if !statement.trim().is_empty() && brace_depth == 0 && paren_depth == 0 {
        parse_top_level_statement(statement.trim(), language, &mut collector);
    }

    collector.summary
}

fn is_destructuring_open(prefix: &str) -> bool {
    let trimmed = prefix.trim();
    let trimmed = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
    if trimmed.contains('=') {
        return false;
    }
    matches!(trimmed, "const" | "let" | "var")
        || trimmed.starts_with("const ")
        || trimmed.starts_with("let ")
        || trimmed.starts_with("var ")
}

fn parse_top_level_statement(stmt: &str, language: LanguageId, collector: &mut SymbolCollector) {
    let mut s = stmt.trim();
    for prefix in [
        "export default ",
        "export ",
        "pub(crate) ",
        "pub(super) ",
        "pub ",
        "async ",
        "public ",
        "private ",
        "protected ",
        "default ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim_start();
        }
    }

    if let Some(rest) = s
        .strip_prefix("function* ")
        .or_else(|| s.strip_prefix("function "))
        .or_else(|| s.strip_prefix("fn "))
        .or_else(|| s.strip_prefix("func "))
        .or_else(|| s.strip_prefix("class "))
        .or_else(|| s.strip_prefix("struct "))
        .or_else(|| s.strip_prefix("enum "))
        .or_else(|| s.strip_prefix("interface "))
        .or_else(|| s.strip_prefix("type "))
    {
        if let Some(name) = take_leading_ident(rest.trim_start()) {
            collector.push_func(name);
        }
        return;
    }

    if matches!(
        language,
        LanguageId::Javascript | LanguageId::Jsx | LanguageId::Typescript | LanguageId::Tsx
    ) {
        if let Some(rest) = s.strip_prefix("const ") {
            parse_js_decl_list(rest, true, collector);
            return;
        }
        if let Some(rest) = s.strip_prefix("let ").or_else(|| s.strip_prefix("var ")) {
            parse_js_decl_list(rest, false, collector);
        }
        return;
    }

    if language == LanguageId::Rust {
        if let Some(rest) = s
            .strip_prefix("const ")
            .or_else(|| s.strip_prefix("static mut "))
            .or_else(|| s.strip_prefix("static "))
            && let Some(name) = take_leading_ident(rest.trim_start())
        {
            collector.push_const(name);
        } else if let Some(rest) = s
            .strip_prefix("let mut ")
            .or_else(|| s.strip_prefix("let "))
            && let Some(name) = take_leading_ident(rest.trim_start())
        {
            collector.push_var(name);
        }
        return;
    }

    if let Some(rest) = s.strip_prefix("const ")
        && let Some(name) = take_leading_ident(rest.trim_start())
    {
        collector.push_const(name);
    } else if let Some(rest) = s.strip_prefix("var ").or_else(|| s.strip_prefix("let "))
        && let Some(name) = take_leading_ident(rest.trim_start())
    {
        collector.push_var(name);
    }
}

fn parse_js_decl_list(rest: &str, is_const: bool, collector: &mut SymbolCollector) {
    let mut segment = String::new();
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;

    for ch in rest.chars() {
        match ch {
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            ',' if bracket_depth == 0 && brace_depth == 0 && paren_depth == 0 => {
                parse_js_single_decl(segment.trim(), is_const, collector);
                segment.clear();
                continue;
            }
            _ => {}
        }
        segment.push(ch);
    }
    if !segment.trim().is_empty() {
        parse_js_single_decl(segment.trim(), is_const, collector);
    }
}

fn parse_js_single_decl(decl: &str, is_const: bool, collector: &mut SymbolCollector) {
    let lhs = decl.split('=').next().unwrap_or(decl).trim();
    if let Some(inner) = lhs.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        for part in inner.split(',') {
            let trimmed = part.trim().trim_start_matches("...");
            let binding = trimmed
                .split(':')
                .next_back()
                .unwrap_or(trimmed)
                .split('=')
                .next()
                .unwrap_or(trimmed)
                .trim();
            if let Some(name) = take_leading_ident(binding) {
                push_decl(collector, name, is_const);
            }
        }
        return;
    }
    if let Some(inner) = lhs.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        for part in inner.split(',') {
            let trimmed = part.trim().trim_start_matches("...");
            let binding = trimmed.split('=').next().unwrap_or(trimmed).trim();
            if let Some(name) = take_leading_ident(binding) {
                push_decl(collector, name, is_const);
            }
        }
        return;
    }
    let clean = lhs.split(':').next().unwrap_or(lhs).trim();
    if let Some(name) = take_leading_ident(clean) {
        push_decl(collector, name, is_const);
    }
}

fn push_decl(collector: &mut SymbolCollector, name: &str, is_const: bool) {
    if is_const {
        collector.push_const(name);
    } else {
        collector.push_var(name);
    }
}

fn take_leading_ident(s: &str) -> Option<&str> {
    let mut end = 0usize;
    for (idx, ch) in s.char_indices() {
        if idx == 0 {
            if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
                end = idx + ch.len_utf8();
            } else {
                return None;
            }
        } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 { None } else { Some(&s[..end]) }
}

fn is_valid_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn is_ignored_keyword(name: &str) -> bool {
    matches!(
        name,
        "if" | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "return"
            | "break"
            | "continue"
            | "true"
            | "false"
            | "null"
            | "undefined"
            | "None"
            | "True"
            | "False"
            | "let"
            | "const"
            | "var"
            | "function"
            | "class"
            | "import"
            | "export"
            | "from"
            | "as"
            | "new"
            | "typeof"
            | "void"
            | "async"
            | "await"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_top_level_js_symbols_without_inner_locals() {
        let source = r#"
let pensja = 4000, premia = 500;
const wyniki = [12, 0, 25];
const { imie, wiek } = uczen;
function cenaBiletu(wiekWidza) {
    const lokalna = wiekWidza * 2;
    let pomocnicza = 0;
    return lokalna + pomocnicza;
}
for (let licznik = 0; licznik < 3; licznik++) {
    const wPetli = licznik;
    console.log(wPetli);
}
class Kino {}
"#;
        let buffer = EditorBuffer::from_raw_text(source);
        let summary = collect_file_scope_summary(&buffer, LanguageId::Javascript);

        assert_eq!(summary.variables, vec!["pensja", "premia"]);
        assert_eq!(summary.constants, vec!["wyniki", "imie", "wiek"]);
        assert_eq!(summary.functions, vec!["cenaBiletu", "Kino"]);
    }

    #[test]
    fn collects_top_level_python_symbols_only() {
        let source = r#"
liczba = 10
imie, nazwisko = "Jan", "Kowalski"

def policz(argument):
    wewnetrzna = argument + 1
    return wewnetrzna

class Uczen:
    pass
"#;
        let buffer = EditorBuffer::from_raw_text(source);
        let summary = collect_file_scope_summary(&buffer, LanguageId::Python);

        assert_eq!(summary.variables, vec!["liczba", "imie", "nazwisko"]);
        assert_eq!(summary.functions, vec!["policz", "Uczen"]);
    }

    #[test]
    fn ignores_declarations_inside_strings_and_comments() {
        let source = r#"
// const nieIstnieje = 1;
/* function komentarz() {} */
const tekst = "let wTekscie = 2;";
let prawdziwa = 3;
"#;
        let buffer = EditorBuffer::from_raw_text(source);
        let summary = collect_file_scope_summary(&buffer, LanguageId::Javascript);

        assert_eq!(summary.constants, vec!["tekst"]);
        assert_eq!(summary.variables, vec!["prawdziwa"]);
        assert!(summary.functions.is_empty());
    }

    #[test]
    fn collects_starter_array_constant_after_multiline_block_comment() {
        let source = r#"/*
  RUNDA 5: Tablica obiektow
  Dane startowe masz juz nizej w tablicy `produkty`.
*/

const produkty = [
  { nazwa: "Myszka", cena: 89.99, stan: 5 },
  { nazwa: "Klawiatura", cena: 199.5, stan: 0 },
];
"#;
        let buffer = EditorBuffer::from_raw_text(source);
        let summary = collect_file_scope_summary(&buffer, LanguageId::Javascript);

        assert_eq!(summary.constants, vec!["produkty"]);
    }
}
