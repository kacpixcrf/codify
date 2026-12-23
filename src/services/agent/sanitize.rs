use crate::models::agent::FileScopeSummary;
use crate::models::editor::LanguageId;

pub fn strip_redeclared_top_level_decls(
    code: &str,
    scope: &FileScopeSummary,
    language: LanguageId,
) -> String {
    if !is_js_ts_language(language)
        || (scope.constants.is_empty() && scope.variables.is_empty())
        || code.trim().is_empty()
    {
        return code.to_owned();
    }

    let bytes = code.as_bytes();
    let mut removed_ranges: Vec<(usize, usize)> = Vec::new();
    let mut idx = 0usize;
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut at_stmt_start = true;

    while idx < bytes.len() {
        if let Some(next_idx) = skip_comment_or_string(bytes, idx) {
            idx = next_idx;
            continue;
        }

        let b = bytes[idx];
        if at_stmt_start && brace_depth == 0 && bracket_depth == 0 && paren_depth == 0 {
            if b.is_ascii_whitespace() {
                idx += 1;
                continue;
            }
            if let Some((stmt_end, next_idx)) =
                match_redeclared_stmt(code, idx, scope)
            {
                removed_ranges.push((idx, stmt_end));
                idx = next_idx;
                at_stmt_start = true;
                continue;
            }
            at_stmt_start = false;
        }

        match b {
            b'{' => brace_depth += 1,
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                if brace_depth == 0 && bracket_depth == 0 && paren_depth == 0 {
                    at_stmt_start = true;
                }
            }
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b';' if brace_depth == 0 && bracket_depth == 0 && paren_depth == 0 => {
                at_stmt_start = true;
            }
            _ => {}
        }
        idx += 1;
    }

    if removed_ranges.is_empty() {
        return code.to_owned();
    }

    let mut out = String::with_capacity(code.len());
    let mut cursor = 0usize;
    for (start, end) in removed_ranges {
        if start > cursor {
            out.push_str(&code[cursor..start]);
        }
        cursor = end;
    }
    if cursor < code.len() {
        out.push_str(&code[cursor..]);
    }

    let cleaned = out.trim_matches(['\r', '\n']);
    if cleaned.trim().is_empty() {
        code.to_owned()
    } else {
        cleaned.to_owned()
    }
}

fn is_js_ts_language(language: LanguageId) -> bool {
    matches!(
        language,
        LanguageId::Javascript | LanguageId::Jsx | LanguageId::Typescript | LanguageId::Tsx
    )
}

fn match_redeclared_stmt(
    code: &str,
    start: usize,
    scope: &FileScopeSummary,
) -> Option<(usize, usize)> {
    let rest = &code[start..];
    let (keyword, declared_list) = if rest.starts_with("const") {
        ("const", &scope.constants)
    } else if rest.starts_with("let") {
        ("let", &scope.variables)
    } else {
        return None;
    };

    let after_kw = start + keyword.len();
    let bytes = code.as_bytes();
    let first_ws = *bytes.get(after_kw)?;
    if !first_ws.is_ascii_whitespace() {
        return None;
    }

    let mut pos = after_kw;
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }

    let ident_start = pos;
    while pos < bytes.len() && is_ident_continue(bytes[pos]) {
        pos += 1;
    }
    if pos == ident_start || !is_ident_start(bytes[ident_start]) {
        return None;
    }
    let ident = &code[ident_start..pos];
    if !declared_list.iter().any(|existing| existing == ident) {
        return None;
    }

    let mut saw_equals = false;
    while pos < bytes.len() {
        if let Some(next_pos) = skip_comment_or_string(bytes, pos) {
            pos = next_pos;
            continue;
        }
        let b = bytes[pos];
        if b.is_ascii_whitespace() {
            pos += 1;
            continue;
        }
        if b == b'=' && bytes.get(pos + 1).copied() != Some(b'=') {
            saw_equals = true;
            pos += 1;
            break;
        }
        if b == b',' || b == b';' {
            return None;
        }
        pos += 1;
    }
    if !saw_equals {
        return None;
    }

    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut stmt_end = None;

    while pos < bytes.len() {
        if let Some(next_pos) = skip_comment_or_string(bytes, pos) {
            pos = next_pos;
            continue;
        }
        let b = bytes[pos];
        match b {
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b',' if brace_depth == 0 && bracket_depth == 0 && paren_depth == 0 => {
                return None;
            }
            b';' if brace_depth == 0 && bracket_depth == 0 && paren_depth == 0 => {
                stmt_end = Some(pos + 1);
                break;
            }
            b'\n'
                if brace_depth == 0
                    && bracket_depth == 0
                    && paren_depth == 0
                    && is_blank_line_or_new_statement(bytes, pos + 1) =>
            {
                stmt_end = Some(pos);
                break;
            }
            _ => {}
        }
        pos += 1;
    }

    let mut end = stmt_end?;
    while end < bytes.len() && matches!(bytes[end], b' ' | b'\t' | b'\r') {
        end += 1;
    }
    while end < bytes.len() && matches!(bytes[end], b'\n' | b'\r') {
        end += 1;
    }
    Some((end, end))
}

fn is_blank_line_or_new_statement(bytes: &[u8], start: usize) -> bool {
    let mut pos = start;
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r') {
        pos += 1;
    }
    if pos >= bytes.len() || bytes[pos] == b'\n' {
        return true;
    }
    let rest = &bytes[pos..];
    for kw in [
        b"const ".as_slice(),
        b"let ".as_slice(),
        b"var ".as_slice(),
        b"function ".as_slice(),
        b"async ".as_slice(),
        b"class ".as_slice(),
        b"export ".as_slice(),
        b"return ".as_slice(),
        b"console.".as_slice(),
    ] {
        if rest.starts_with(kw) {
            return true;
        }
    }
    false
}

fn skip_comment_or_string(bytes: &[u8], start: usize) -> Option<usize> {
    let b = *bytes.get(start)?;
    if b == b'/' {
        let next = bytes.get(start + 1).copied()?;
        if next == b'/' {
            let mut pos = start + 2;
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
            return Some(pos);
        }
        if next == b'*' {
            let mut pos = start + 2;
            while pos + 1 < bytes.len() {
                if bytes[pos] == b'*' && bytes[pos + 1] == b'/' {
                    return Some(pos + 2);
                }
                pos += 1;
            }
            return Some(bytes.len());
        }
        return None;
    }
    if matches!(b, b'\'' | b'"' | b'`') {
        let mut pos = start + 1;
        while pos < bytes.len() {
            if bytes[pos] == b'\\' {
                pos = (pos + 2).min(bytes.len());
                continue;
            }
            if bytes[pos] == b {
                return Some(pos + 1);
            }
            pos += 1;
        }
        return Some(bytes.len());
    }
    None
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_duplicate_top_level_const_array_and_keeps_functions() {
        let scope = FileScopeSummary {
            constants: vec!["produkty".to_owned()],
            variables: Vec::new(),
            functions: Vec::new(),
        };
        let answer = r#"const produkty = [
  { nazwa: "Laptop", cena: 3000, stan: 5 },
  { nazwa: "Myszka", cena: 50, stan: 0 }
];

function dostepneProdukty(lista) {
  return lista
    .filter(produkt => produkt.stan > 0)
    .map(produkt => produkt.nazwa);
}

console.log(dostepneProdukty(produkty));"#;

        let sanitized = strip_redeclared_top_level_decls(answer, &scope, LanguageId::Javascript);
        assert!(!sanitized.contains("const produkty"));
        assert!(!sanitized.contains("Laptop"));
        assert!(sanitized.starts_with("function dostepneProdukty(lista)"));
        assert!(sanitized.contains("console.log(dostepneProdukty(produkty));"));
    }

    #[test]
    fn strips_semicolonless_duplicate_const_and_preserves_inner_locals() {
        let scope = FileScopeSummary {
            constants: vec!["produkty".to_owned()],
            variables: vec!["liczba".to_owned()],
            functions: Vec::new(),
        };
        let answer = "const produkty = [\n  { nazwa: \"A\" }\n]\n\nfunction test() {\n  const produkty = [];\n  let liczba = 1;\n  return produkty.length + liczba;\n}";
        let sanitized = strip_redeclared_top_level_decls(answer, &scope, LanguageId::Javascript);
        assert!(sanitized.starts_with("function test()"));
        assert!(sanitized.contains("const produkty = [];"));
        assert!(sanitized.contains("let liczba = 1;"));
    }

    #[test]
    fn keeps_original_output_if_stripping_would_make_it_empty() {
        let scope = FileScopeSummary {
            constants: vec!["produkty".to_owned()],
            variables: Vec::new(),
            functions: Vec::new(),
        };
        let only_decl = "const produkty = [1, 2, 3];";
        assert_eq!(
            strip_redeclared_top_level_decls(only_decl, &scope, LanguageId::Javascript),
            only_decl
        );
    }

    #[test]
    fn skips_multi_declarator_and_non_js_languages() {
        let scope = FileScopeSummary {
            constants: vec!["a".to_owned()],
            variables: Vec::new(),
            functions: Vec::new(),
        };
        let multi = "const a = 1, b = 2;\nconsole.log(b);";
        assert_eq!(
            strip_redeclared_top_level_decls(multi, &scope, LanguageId::Javascript),
            multi
        );
        let python = "const a = 1;\nprint(a)";
        assert_eq!(
            strip_redeclared_top_level_decls(python, &scope, LanguageId::Python),
            python
        );
    }
}
