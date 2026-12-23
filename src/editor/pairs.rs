use crate::models::editor::LanguageId;

pub fn closing_pair_for(open: char, language: LanguageId) -> Option<char> {
    match open {
        '{' => Some('}'),
        '(' => Some(')'),
        '[' => Some(']'),
        '"' => Some('"'),
        '\'' if !matches!(
            language,
            LanguageId::Plain | LanguageId::Markdown | LanguageId::Json | LanguageId::Gitignore | LanguageId::Rust
        ) =>
        {
            Some('\'')
        }
        '`' if matches!(
            language,
            LanguageId::Javascript
                | LanguageId::Jsx
                | LanguageId::Typescript
                | LanguageId::Tsx
                | LanguageId::Markdown
                | LanguageId::Shell
                | LanguageId::Go
                | LanguageId::Sql
                | LanguageId::Php
        ) =>
        {
            Some('`')
        }
        _ => None,
    }
}

pub fn is_closing_pair(ch: char, language: LanguageId) -> bool {
    match ch {
        '}' | ')' | ']' | '"' => true,
        '\'' => !matches!(
            language,
            LanguageId::Plain | LanguageId::Markdown | LanguageId::Json | LanguageId::Gitignore | LanguageId::Rust
        ),
        '`' => matches!(
            language,
            LanguageId::Javascript
                | LanguageId::Jsx
                | LanguageId::Typescript
                | LanguageId::Tsx
                | LanguageId::Markdown
                | LanguageId::Shell
                | LanguageId::Go
                | LanguageId::Sql
                | LanguageId::Php
        ),
        _ => false,
    }
}

pub fn should_auto_close_pair(
    open: char,
    prev_char: Option<char>,
    next_char: Option<char>,
    language: LanguageId,
) -> bool {
    let Some(close) = closing_pair_for(open, language) else {
        return false;
    };
    if prev_char == Some('\\') {
        return false;
    }
    if open == close {
        if open == '\'' && prev_char.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            return false;
        }
        if prev_char == Some(open) {
            return false;
        }
        return !next_char.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == open);
    }
    !next_char.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

pub fn should_skip_closing(
    ch: char,
    prev_char: Option<char>,
    next_char: Option<char>,
    language: LanguageId,
) -> bool {
    prev_char != Some('\\') && is_closing_pair(ch, language) && next_char == Some(ch)
}

pub fn is_empty_pair(
    prev_char: Option<char>,
    next_char: Option<char>,
    language: LanguageId,
) -> bool {
    match (prev_char, next_char) {
        (Some(open), Some(close)) => closing_pair_for(open, language) == Some(close),
        _ => false,
    }
}

pub fn should_split_pair_on_enter(
    prev_char: Option<char>,
    next_char: Option<char>,
    line_prefix: &str,
    line_suffix: &str,
    language: LanguageId,
) -> bool {
    if matches!(
        (prev_char, next_char),
        (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']'))
    ) {
        return true;
    }
    if prev_char == Some('>')
        && next_char == Some('<')
        && matches!(
            language,
            LanguageId::Html | LanguageId::Jsx | LanguageId::Tsx | LanguageId::Xml | LanguageId::Svg
        )
    {
        return has_matching_tag_pair(line_prefix, line_suffix);
    }
    false
}

pub fn auto_close_tag_for_prefix(
    line_prefix_with_gt: &str,
    line_suffix: &str,
    language: LanguageId,
) -> Option<String> {
    if !matches!(
        language,
        LanguageId::Html | LanguageId::Jsx | LanguageId::Tsx | LanguageId::Xml | LanguageId::Svg
    ) {
        return None;
    }
    if !line_prefix_with_gt.ends_with('>')
        || line_prefix_with_gt.ends_with("/>")
        || line_prefix_with_gt.ends_with("=>")
        || line_prefix_with_gt.ends_with("->")
        || line_prefix_with_gt.ends_with("-->")
    {
        return None;
    }
    let open_idx = find_unquoted_tag_start(line_prefix_with_gt)?;
    let inside = &line_prefix_with_gt[open_idx + 1..line_prefix_with_gt.len() - 1];
    let trimmed = inside.trim_start();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('!')
        || trimmed.starts_with('?')
    {
        return None;
    }
    let tag_name: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ':' || *c == '.')
        .collect();
    if tag_name.is_empty() {
        return None;
    }
    let first_char = tag_name.chars().next()?;
    if !first_char.is_ascii_alphabetic() && first_char != '_' {
        return None;
    }
    if language == LanguageId::Html && is_void_html_tag(&tag_name) {
        return None;
    }
    let expected_close = format!("</{tag_name}>");
    if line_suffix.trim_start().starts_with(&expected_close) {
        return None;
    }
    Some(expected_close)
}

pub fn comment_tokens(language: LanguageId) -> Option<(&'static str, &'static str)> {
    match language {
        LanguageId::Javascript
        | LanguageId::Jsx
        | LanguageId::Typescript
        | LanguageId::Tsx
        | LanguageId::Jsonc
        | LanguageId::Scss
        | LanguageId::Less
        | LanguageId::Stylus
        | LanguageId::Rust
        | LanguageId::C
        | LanguageId::Cpp
        | LanguageId::ObjectiveC
        | LanguageId::Php
        | LanguageId::Go
        | LanguageId::Java
        | LanguageId::Kotlin
        | LanguageId::Swift
        | LanguageId::Dart
        | LanguageId::CSharp
        | LanguageId::FSharp
        | LanguageId::Zig
        | LanguageId::Groovy
        | LanguageId::Scala
        | LanguageId::ActionScript
        | LanguageId::Solidity
        | LanguageId::Glsl
        | LanguageId::Wgsl
        | LanguageId::Protobuf
        | LanguageId::Typst
        | LanguageId::Terraform => Some(("//", "")),
        LanguageId::Yaml
        | LanguageId::Toml
        | LanguageId::Ini
        | LanguageId::Shell
        | LanguageId::Fish
        | LanguageId::Env
        | LanguageId::Dockerfile
        | LanguageId::Gitignore
        | LanguageId::Makefile
        | LanguageId::CMake
        | LanguageId::Properties
        | LanguageId::Nginx
        | LanguageId::Graphql
        | LanguageId::Python
        | LanguageId::Ruby
        | LanguageId::Perl
        | LanguageId::Elixir
        | LanguageId::Julia
        | LanguageId::Nim
        | LanguageId::Crystal
        | LanguageId::Nix
        | LanguageId::Tcl
        | LanguageId::R => Some(("#", "")),
        LanguageId::Sql | LanguageId::Lua | LanguageId::Haskell | LanguageId::Elm => {
            Some(("--", ""))
        }
        LanguageId::Clojure | LanguageId::Lisp | LanguageId::Assembly => Some((";", "")),
        LanguageId::Erlang | LanguageId::Latex | LanguageId::Bibtex | LanguageId::Matlab => {
            Some(("%", ""))
        }
        LanguageId::Batch => Some(("REM ", "")),
        LanguageId::Css => Some(("/*", "*/")),
        LanguageId::Html
        | LanguageId::Xml
        | LanguageId::Svg
        | LanguageId::Vue
        | LanguageId::Svelte
        | LanguageId::Markdown => Some(("<!--", "-->")),
        LanguageId::Ocaml => Some(("(*", "*)")),
        LanguageId::Pascal => Some(("{", "}")),
        LanguageId::AppleScript => Some(("--", "")),
        LanguageId::Dot => Some(("//", "")),
        LanguageId::Json
        | LanguageId::Diff
        | LanguageId::Rst
        | LanguageId::Textile
        | LanguageId::AsciiDoc
        | LanguageId::Plain => None,
    }
}

fn has_matching_tag_pair(line_prefix: &str, line_suffix: &str) -> bool {
    let Some(open_idx) = find_unquoted_tag_start(line_prefix) else {
        return false;
    };
    let open_inside = line_prefix[open_idx + 1..].trim_start();
    if open_inside.starts_with('/') || open_inside.starts_with('!') {
        return false;
    }
    let open_name: String = open_inside
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ':' || *c == '.')
        .collect();
    if open_name.is_empty() {
        return false;
    }
    let close_prefix = format!("</{open_name}");
    line_suffix.starts_with(&close_prefix)
}

fn find_unquoted_tag_start(text: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut last_lt: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '<' => last_lt = Some(idx),
            None if ch == '>' && idx + ch.len_utf8() < text.len() => last_lt = None,
            None => {}
        }
    }
    last_lt
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_lowercase().as_str(),
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_pairs_auto_close_and_skip() {
        assert_eq!(closing_pair_for('{', LanguageId::Javascript), Some('}'));
        assert!(should_auto_close_pair('{', Some(' '), None, LanguageId::Javascript));
        assert!(!should_auto_close_pair('(', Some(' '), Some('x'), LanguageId::Javascript));
        assert!(should_skip_closing('}', Some('{'), Some('}'), LanguageId::Javascript));
        assert!(is_empty_pair(Some('{'), Some('}'), LanguageId::Javascript));
        assert!(!is_empty_pair(Some('{'), Some(' '), LanguageId::Javascript));
    }

    #[test]
    fn quote_rules_avoid_apostrophe_pairing() {
        assert!(!should_auto_close_pair(
            '\'',
            Some('n'),
            Some('t'),
            LanguageId::Javascript
        ));
        assert!(should_auto_close_pair(
            '"',
            Some('='),
            Some(' '),
            LanguageId::Html
        ));
        assert_eq!(closing_pair_for('\'', LanguageId::Plain), None);
    }

    #[test]
    fn html_tag_auto_close_ignores_void_and_arrows() {
        assert_eq!(
            auto_close_tag_for_prefix("<div class=\"box\">", "", LanguageId::Html),
            Some("</div>".to_string())
        );
        assert_eq!(
            auto_close_tag_for_prefix("<br>", "", LanguageId::Html),
            None
        );
        assert_eq!(
            auto_close_tag_for_prefix("const f = () =>", "", LanguageId::Javascript),
            None
        );
        assert_eq!(
            auto_close_tag_for_prefix("<Card>", "", LanguageId::Tsx),
            Some("</Card>".to_string())
        );
    }

    #[test]
    fn enter_pair_split_handles_braces_and_tags() {
        assert!(should_split_pair_on_enter(
            Some('{'),
            Some('}'),
            "function cos() {",
            "}",
            LanguageId::Javascript
        ));
        assert!(should_split_pair_on_enter(
            Some('>'),
            Some('<'),
            "<div>",
            "</div>",
            LanguageId::Html
        ));
        assert!(!should_split_pair_on_enter(
            Some('>'),
            Some('<'),
            "a >",
            "< b",
            LanguageId::Javascript
        ));
    }

    #[test]
    fn comment_tokens_and_xml_tags_match_added_languages() {
        assert_eq!(comment_tokens(LanguageId::Rust), Some(("//", "")));
        assert_eq!(comment_tokens(LanguageId::Cpp), Some(("//", "")));
        assert_eq!(comment_tokens(LanguageId::Go), Some(("//", "")));
        assert_eq!(comment_tokens(LanguageId::Scss), Some(("//", "")));
        assert_eq!(comment_tokens(LanguageId::Python), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Yaml), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Toml), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Shell), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Env), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Dockerfile), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Gitignore), Some(("#", "")));
        assert_eq!(comment_tokens(LanguageId::Sql), Some(("--", "")));
        assert_eq!(comment_tokens(LanguageId::Xml), Some(("<!--", "-->")));
        assert_eq!(comment_tokens(LanguageId::Svg), Some(("<!--", "-->")));
        assert_eq!(
            auto_close_tag_for_prefix("<rect>", "", LanguageId::Svg),
            Some("</rect>".to_string())
        );
        assert_eq!(closing_pair_for('\'', LanguageId::Rust), None);
    }
}
