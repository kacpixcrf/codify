use crate::constants::editor::HIGHLIGHT_CHECKPOINT_STRIDE;
use crate::editor::buffer::EditorBuffer;
use crate::models::editor::LanguageId;
use crate::ui::theme::colors::{is_light_mode, palette};
use egui::Color32;
use std::str::FromStr;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start_byte: usize,
    pub end_byte: usize,
    pub color: Color32,
}

#[derive(Debug, Clone)]
struct HighlightCheckpoint {
    state: ParseState,
    scope_stack: ScopeStack,
}

#[derive(Debug, Clone)]
pub struct DocumentHighlightCache {
    cached_revision: Option<u64>,
    cached_language: LanguageId,
    cached_file_name: String,
    cached_syntax_index: usize,
    cached_light_mode: bool,
    lines: Vec<Vec<HighlightSpan>>,
    checkpoints: Vec<HighlightCheckpoint>,
    next_state: Option<ParseState>,
    scope_stack: ScopeStack,
    scratch_line: String,
}

impl Default for DocumentHighlightCache {
    fn default() -> Self {
        Self {
            cached_revision: None,
            cached_language: LanguageId::Plain,
            cached_file_name: String::new(),
            cached_syntax_index: usize::MAX,
            cached_light_mode: false,
            lines: Vec::new(),
            checkpoints: Vec::new(),
            next_state: None,
            scope_stack: ScopeStack::new(),
            scratch_line: String::new(),
        }
    }
}

pub struct SyntaxHighlighter {
    syntax_set: SyntaxSet,
    plain_text_index: usize,
    scopes: ThemeScopes,
}

struct ThemeScopes {
    source_scope: Option<Scope>,
    comment: Option<Scope>,
    invalid: Option<Scope>,
    string: Option<Scope>,
    numeric: Option<Scope>,
    constant_lang: Option<Scope>,
    operator: Option<Scope>,
    keyword: Option<Scope>,
    storage_type: Option<Scope>,
    tag: Option<Scope>,
    attribute: Option<Scope>,
    function_entity: Option<Scope>,
    function_support: Option<Scope>,
    function_var: Option<Scope>,
    type_entity: Option<Scope>,
    type_support: Option<Scope>,
    variable: Option<Scope>,
    property_name: Option<Scope>,
    markup_heading: Option<Scope>,
    markup_heading_punct: Option<Scope>,
    markup_section: Option<Scope>,
    markup_bold: Option<Scope>,
    markup_italic: Option<Scope>,
    markup_raw_inline: Option<Scope>,
    markup_raw_block: Option<Scope>,
    markup_code_fence: Option<Scope>,
    markup_lang_name: Option<Scope>,
    markup_link: Option<Scope>,
    markup_link_desc: Option<Scope>,
    markup_quote: Option<Scope>,
    markup_quote_punct: Option<Scope>,
    markup_list_bullet: Option<Scope>,
    markup_separator: Option<Scope>,
    markup_thematic_break: Option<Scope>,
    punctuation: Option<Scope>,
}

fn matches_prefix(prefix: Option<Scope>, target: Scope) -> bool {
    prefix.is_some_and(|p| p.is_prefix_of(target))
}

impl ThemeScopes {
    fn new() -> Self {
        let parse = |s: &str| Scope::from_str(s).ok();
        Self {
            source_scope: parse("source"),
            comment: parse("comment"),
            invalid: parse("invalid"),
            string: parse("string"),
            numeric: parse("constant.numeric"),
            constant_lang: parse("constant.language"),
            operator: parse("keyword.operator"),
            keyword: parse("keyword"),
            storage_type: parse("storage.type"),
            tag: parse("entity.name.tag"),
            attribute: parse("entity.other.attribute-name"),
            function_entity: parse("entity.name.function"),
            function_support: parse("support.function"),
            function_var: parse("variable.function"),
            type_entity: parse("entity.name.type"),
            type_support: parse("support.type"),
            variable: parse("variable"),
            property_name: parse("support.type.property-name"),
            markup_heading: parse("markup.heading"),
            markup_heading_punct: parse("punctuation.definition.heading"),
            markup_section: parse("entity.name.section"),
            markup_bold: parse("markup.bold"),
            markup_italic: parse("markup.italic"),
            markup_raw_inline: parse("markup.raw.inline"),
            markup_raw_block: parse("markup.raw.code-fence"),
            markup_code_fence: parse("punctuation.definition.raw.code-fence"),
            markup_lang_name: parse("constant.other.language-name"),
            markup_link: parse("markup.underline.link"),
            markup_link_desc: parse("meta.link.inline.description"),
            markup_quote: parse("markup.quote"),
            markup_quote_punct: parse("punctuation.definition.blockquote"),
            markup_list_bullet: parse("punctuation.definition.list_item"),
            markup_separator: parse("meta.separator"),
            markup_thematic_break: parse("punctuation.definition.thematic-break"),
            punctuation: parse("punctuation"),
        }
    }

    fn color_for_stack(&self, stack: &ScopeStack) -> Color32 {
        for &scope in stack.as_slice().iter().rev() {
            if matches_prefix(self.comment, scope)
                || matches_prefix(self.markup_quote_punct, scope)
            {
                return palette().syntax_comment;
            }
            if matches_prefix(self.invalid, scope) {
                return palette().syntax_invalid;
            }
            if matches_prefix(self.string, scope) || matches_prefix(self.markup_raw_inline, scope) {
                return palette().syntax_string;
            }
            if matches_prefix(self.numeric, scope) {
                return palette().syntax_number;
            }
            if matches_prefix(self.constant_lang, scope)
                || matches_prefix(self.tag, scope)
                || matches_prefix(self.markup_heading, scope)
                || matches_prefix(self.markup_heading_punct, scope)
                || matches_prefix(self.markup_section, scope)
            {
                return palette().syntax_tag;
            }
            if matches_prefix(self.operator, scope) {
                return palette().syntax_operator;
            }
            if matches_prefix(self.storage_type, scope) {
                return palette().syntax_tag;
            }
            if matches_prefix(self.keyword, scope) || matches_prefix(self.markup_italic, scope) {
                return palette().syntax_keyword;
            }
            if matches_prefix(self.function_entity, scope)
                || matches_prefix(self.function_support, scope)
                || matches_prefix(self.function_var, scope)
                || matches_prefix(self.markup_bold, scope)
            {
                return palette().syntax_function;
            }
            if matches_prefix(self.type_entity, scope)
                || matches_prefix(self.type_support, scope)
                || matches_prefix(self.markup_lang_name, scope)
                || matches_prefix(self.markup_link_desc, scope)
            {
                return palette().syntax_type;
            }
            if matches_prefix(self.attribute, scope)
                || matches_prefix(self.variable, scope)
                || matches_prefix(self.property_name, scope)
                || matches_prefix(self.markup_link, scope)
            {
                return palette().syntax_variable;
            }
            if matches_prefix(self.markup_quote, scope) {
                return palette().syntax_comment;
            }
            if matches_prefix(self.markup_list_bullet, scope) {
                return palette().syntax_number;
            }
            if matches_prefix(self.markup_code_fence, scope)
                || matches_prefix(self.markup_separator, scope)
                || matches_prefix(self.markup_thematic_break, scope)
            {
                return palette().syntax_keyword;
            }
            if matches_prefix(self.punctuation, scope) {
                return palette().syntax_operator;
            }
            if matches_prefix(self.source_scope, scope) {
                return palette().text_primary;
            }
            if matches_prefix(self.markup_raw_block, scope) {
                return palette().syntax_string;
            }
        }
        palette().text_primary
    }
}

impl Default for SyntaxHighlighter {
    fn default() -> Self {
        Self::new()
    }
}

impl SyntaxHighlighter {
    pub fn new() -> Self {
        let syntax_set = two_face::syntax::extra_newlines();
        let plain_name = syntax_set.find_syntax_plain_text().name.as_str();
        let plain_text_index = syntax_set
            .syntaxes()
            .iter()
            .position(|syntax| syntax.name == plain_name)
            .unwrap_or(0);
        Self {
            syntax_set,
            plain_text_index,
            scopes: ThemeScopes::new(),
        }
    }

    fn find_syntax_index_by_name(&self, name: &str) -> Option<usize> {
        self.syntax_set
            .syntaxes()
            .iter()
            .position(|syntax| syntax.name == name)
    }

    fn find_syntax_index_by_extension(&self, ext: &str) -> Option<usize> {
        if ext.is_empty() {
            return None;
        }
        self.syntax_set.syntaxes().iter().position(|syntax| {
            syntax
                .file_extensions
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(ext))
        })
    }

    fn syntax_name_for_language(lang: LanguageId, file_name: &str) -> Option<&'static str> {
        let name = match lang {
            LanguageId::Javascript => "JavaScript",
            LanguageId::Jsx | LanguageId::Tsx => "TypeScriptReact",
            LanguageId::Typescript => "TypeScript",
            LanguageId::Json | LanguageId::Jsonc => "JSON",
            LanguageId::Html => "HTML",
            LanguageId::Css => "CSS",
            LanguageId::Scss => {
                if file_name
                    .rsplit_once('.')
                    .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sass"))
                {
                    "Sass"
                } else {
                    "SCSS"
                }
            }
            LanguageId::Less => "Less",
            LanguageId::Stylus => "Stylus",
            LanguageId::Vue => "Vue Component",
            LanguageId::Svelte => "Svelte",
            LanguageId::Graphql => "GraphQL",
            LanguageId::Xml | LanguageId::Svg => "XML",
            LanguageId::Markdown => "Markdown",
            LanguageId::Yaml => "YAML",
            LanguageId::Toml => "TOML",
            LanguageId::Ini => "INI",
            LanguageId::Shell => "Bourne Again Shell (bash)",
            LanguageId::Fish => "Fish",
            LanguageId::Env => "DotENV",
            LanguageId::Dockerfile => "Dockerfile",
            LanguageId::Gitignore => {
                let lower = file_name.to_ascii_lowercase();
                if lower == ".gitconfig" {
                    "Git Config"
                } else if lower == ".gitattributes" {
                    "Git Attributes"
                } else {
                    "Git Ignore"
                }
            }
            LanguageId::Makefile => "Makefile",
            LanguageId::CMake => "CMake",
            LanguageId::Diff => "Diff",
            LanguageId::Batch => "Batch File",
            LanguageId::Properties => "Java Properties",
            LanguageId::Dot => "Graphviz (DOT)",
            LanguageId::Nginx => "nginx",
            LanguageId::Terraform => "Terraform",
            LanguageId::Protobuf => "Protocol Buffer",
            LanguageId::Python => "Python",
            LanguageId::Rust => "Rust",
            LanguageId::C => "C",
            LanguageId::Cpp => "C++",
            LanguageId::ObjectiveC => "Objective-C",
            LanguageId::Php => "PHP",
            LanguageId::Sql => "SQL",
            LanguageId::Go => "Go",
            LanguageId::Java => "Java",
            LanguageId::Kotlin => "Kotlin",
            LanguageId::Swift => "Swift",
            LanguageId::Dart => "Dart",
            LanguageId::CSharp => "C#",
            LanguageId::FSharp => "F#",
            LanguageId::Zig => "Zig",
            LanguageId::Nix => "Nix",
            LanguageId::Lua => "Lua",
            LanguageId::Ruby => "Ruby",
            LanguageId::Perl => "Perl",
            LanguageId::Groovy => "Groovy",
            LanguageId::Scala => "Scala",
            LanguageId::Haskell => "Haskell",
            LanguageId::Clojure => "Clojure",
            LanguageId::Erlang => "Erlang",
            LanguageId::Elixir => "Elixir",
            LanguageId::Elm => "Elm",
            LanguageId::Ocaml => "OCaml",
            LanguageId::Pascal => "Pascal",
            LanguageId::Lisp => "Lisp",
            LanguageId::Tcl => "Tcl",
            LanguageId::ActionScript => "ActionScript",
            LanguageId::AppleScript => "AppleScript",
            LanguageId::Julia => "Julia",
            LanguageId::Nim => "Nim",
            LanguageId::Crystal => "Crystal",
            LanguageId::Solidity => "Solidity",
            LanguageId::Glsl => "GLSL",
            LanguageId::Wgsl => "WGSL",
            LanguageId::Assembly => "x86_64 Assembly",
            LanguageId::Latex => "LaTeX",
            LanguageId::Bibtex => "BibTeX",
            LanguageId::Rst => "reStructuredText",
            LanguageId::Textile => "Textile",
            LanguageId::AsciiDoc => "AsciiDoc (Asciidoctor)",
            LanguageId::Typst => "Typst",
            LanguageId::Matlab => "MATLAB",
            LanguageId::R => "R",
            LanguageId::Plain => return None,
        };
        Some(name)
    }

    fn syntax_index_for_file(&self, lang: LanguageId, file_name: &str) -> usize {
        if let Some(name) = Self::syntax_name_for_language(lang, file_name)
            && let Some(idx) = self.find_syntax_index_by_name(name)
        {
            return idx;
        }
        if !file_name.is_empty() {
            if let Some(idx) = self.find_syntax_index_by_extension(file_name) {
                return idx;
            }
            if let Some((stem, ext)) = file_name.rsplit_once('.')
                && !stem.is_empty()
                && let Some(idx) = self.find_syntax_index_by_extension(ext)
            {
                return idx;
            }
        }
        self.plain_text_index
    }

    fn syntax_by_index(&self, idx: usize) -> &SyntaxReference {
        self.syntax_set
            .syntaxes()
            .get(idx)
            .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
    }

    pub fn ensure_highlighted_through(
        &self,
        cache: &mut DocumentHighlightCache,
        buffer: &EditorBuffer,
        language: LanguageId,
        file_name: &str,
        target_end_line: usize,
    ) {
        let rev = buffer.revision();
        let light_mode = is_light_mode();
        let key_changed = cache.cached_language != language
            || cache.cached_file_name != file_name
            || cache.cached_light_mode != light_mode
            || cache.cached_revision.is_none();

        if key_changed {
            let syntax_idx = self.syntax_index_for_file(language, file_name);
            cache.cached_revision = Some(rev);
            cache.cached_language = language;
            cache.cached_file_name.clear();
            cache.cached_file_name.push_str(file_name);
            cache.cached_syntax_index = syntax_idx;
            cache.cached_light_mode = light_mode;
            cache.lines.clear();
            cache.checkpoints.clear();
            cache.scope_stack = ScopeStack::new();
            cache.next_state = (syntax_idx != self.plain_text_index)
                .then(|| ParseState::new(self.syntax_by_index(syntax_idx)));
        } else if cache.cached_syntax_index == self.plain_text_index {
            cache.cached_revision = Some(rev);
            return;
        } else if let Some(prev_rev) = cache.cached_revision
            && prev_rev != rev
        {
            cache.cached_revision = Some(rev);
            let dirty_line = buffer.earliest_dirty_line_since(prev_rev).unwrap_or(0);
            if dirty_line < cache.lines.len() {
                let cp_idx = dirty_line / HIGHLIGHT_CHECKPOINT_STRIDE;
                if let Some(cp) = cache.checkpoints.get(cp_idx).cloned() {
                    let resume_line = cp_idx * HIGHLIGHT_CHECKPOINT_STRIDE;
                    cache.lines.truncate(resume_line);
                    cache.checkpoints.truncate(cp_idx);
                    cache.next_state = Some(cp.state);
                    cache.scope_stack = cp.scope_stack;
                } else {
                    cache.lines.clear();
                    cache.checkpoints.clear();
                    let syntax = self.syntax_by_index(cache.cached_syntax_index);
                    cache.next_state = Some(ParseState::new(syntax));
                    cache.scope_stack = ScopeStack::new();
                }
            }
        }

        if cache.cached_syntax_index == self.plain_text_index {
            return;
        }

        let max_line = target_end_line.min(buffer.line_count());
        while cache.lines.len() < max_line {
            let line_idx = cache.lines.len();
            if line_idx.is_multiple_of(HIGHLIGHT_CHECKPOINT_STRIDE)
                && let Some(state) = cache.next_state.as_ref()
                && line_idx / HIGHLIGHT_CHECKPOINT_STRIDE == cache.checkpoints.len()
            {
                cache.checkpoints.push(HighlightCheckpoint {
                    state: state.clone(),
                    scope_stack: cache.scope_stack.clone(),
                });
            }

            buffer.append_line_text_to(line_idx, &mut cache.scratch_line);
            let raw_len = cache.scratch_line.len();
            cache.scratch_line.push('\n');

            let spans = if let Some(state) = cache.next_state.as_mut() {
                match state.parse_line(&cache.scratch_line, &self.syntax_set) {
                    Ok(ops) => {
                        let mut result = Vec::new();
                        let mut prev_byte = 0usize;
                        for (byte_idx, op) in ops {
                            let clamped = byte_idx.min(raw_len);
                            if clamped > prev_byte {
                                let color = self.scopes.color_for_stack(&cache.scope_stack);
                                push_merged_span(&mut result, prev_byte, clamped, color);
                                prev_byte = clamped;
                            }
                            let _ = cache.scope_stack.apply(&op);
                        }
                        if prev_byte < raw_len {
                            let color = self.scopes.color_for_stack(&cache.scope_stack);
                            push_merged_span(&mut result, prev_byte, raw_len, color);
                        }
                        result
                    }
                    Err(_) => vec![HighlightSpan {
                        start_byte: 0,
                        end_byte: raw_len,
                        color: palette().text_primary,
                    }],
                }
            } else {
                Vec::new()
            };
            cache.lines.push(spans);
        }
    }

    pub fn line_spans<'a>(
        &self,
        cache: &'a DocumentHighlightCache,
        line_idx: usize,
    ) -> &'a [HighlightSpan] {
        cache
            .lines
            .get(line_idx)
            .map_or(&[], Vec::as_slice)
    }
}

fn push_merged_span(
    spans: &mut Vec<HighlightSpan>,
    start_byte: usize,
    end_byte: usize,
    color: Color32,
) {
    if let Some(last) = spans.last_mut()
        && last.color == color
        && last.end_byte == start_byte
    {
        last.end_byte = end_byte;
        return;
    }
    spans.push(HighlightSpan {
        start_byte,
        end_byte,
        color,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_javascript_keywords_and_strings() {
        let highlighter = SyntaxHighlighter::new();
        let buffer = EditorBuffer::from_raw_text("const greeting = 'hello';\n");
        let mut cache = DocumentHighlightCache::default();
        highlighter.ensure_highlighted_through(
            &mut cache,
            &buffer,
            LanguageId::Javascript,
            "app.js",
            1,
        );
        let spans = highlighter.line_spans(&cache, 0);
        assert!(!spans.is_empty());
        assert!(spans.iter().any(|span| span.color == palette().syntax_string));
    }

    #[test]
    fn incremental_checkpoint_matches_fresh_highlight_after_late_line_edit() {
        let highlighter = SyntaxHighlighter::new();
        let mut source = String::new();
        for idx in 0..96 {
            source.push_str(&format!("const val{idx} = {idx};\n"));
        }
        let mut buffer = EditorBuffer::from_raw_text(&source);
        let mut inc_cache = DocumentHighlightCache::default();
        highlighter.ensure_highlighted_through(
            &mut inc_cache,
            &buffer,
            LanguageId::Javascript,
            "index.js",
            96,
        );
        assert_eq!(inc_cache.checkpoints.len(), 2);

        let edit_pos = buffer.line_col_to_char(80, 12);
        buffer.set_cursor(edit_pos, false);
        buffer.insert_text(" + 'tail'");

        highlighter.ensure_highlighted_through(
            &mut inc_cache,
            &buffer,
            LanguageId::Javascript,
            "index.js",
            96,
        );

        let mut fresh_cache = DocumentHighlightCache::default();
        highlighter.ensure_highlighted_through(
            &mut fresh_cache,
            &buffer,
            LanguageId::Javascript,
            "index.js",
            96,
        );

        for line in 0..96 {
            assert_eq!(
                highlighter.line_spans(&inc_cache, line),
                highlighter.line_spans(&fresh_cache, line)
            );
        }
    }

    #[test]
    fn resolves_and_highlights_expanded_languages() {
        let highlighter = SyntaxHighlighter::new();
        let samples = [
            (LanguageId::Scss, "style.scss", "$accent: #ffffff;\nbody { color: $accent; }\n"),
            (LanguageId::Scss, "style.sass", "$accent: #fff\nbody\n  color: $accent\n"),
            (LanguageId::Typescript, "app.ts", "const count: number = 1;\n"),
            (LanguageId::Tsx, "App.tsx", "export const App = () => <div>ok</div>;\n"),
            (LanguageId::Jsx, "App.jsx", "export const App = () => <div>ok</div>;\n"),
            (LanguageId::Xml, "pom.xml", "<config name=\"app\">value</config>\n"),
            (LanguageId::Svg, "logo.svg", "<svg viewBox=\"0 0 16 16\"></svg>\n"),
            (LanguageId::Yaml, "app.yaml", "name: \"codify\"\nenabled: true\n"),
            (LanguageId::Toml, "Cargo.toml", "[package]\nname = \"codify\"\n"),
            (LanguageId::Ini, "app.ini", "[core]\neditor = codify\n"),
            (LanguageId::Shell, "build.sh", "export CODIFY=\"ready\"\necho \"$CODIFY\"\n"),
            (LanguageId::Env, ".env", "APP_ENV=\"production\"\nPORT=8080\n"),
            (LanguageId::Dockerfile, "Dockerfile", "FROM rust:1.85\nRUN echo \"ok\"\n"),
            (LanguageId::Gitignore, ".gitignore", "/target\n*.log\n"),
            (LanguageId::Gitignore, ".gitconfig", "[user]\n\tname = dev\n"),
            (LanguageId::Gitignore, ".gitattributes", "* text=auto\n"),
            (LanguageId::Makefile, "Makefile", "all:\n\techo \"ok\"\n"),
            (LanguageId::CMake, "CMakeLists.txt", "cmake_minimum_required(VERSION 3.20)\n"),
            (LanguageId::Diff, "a.diff", "--- a/file\n+++ b/file\n+added\n"),
            (LanguageId::Python, "main.py", "def greet(name):\n    return \"hi\"\n"),
            (LanguageId::Rust, "main.rs", "fn main() { let s = \"ok\"; }\n"),
            (LanguageId::C, "main.c", "int main(void) { return 0; }\n"),
            (LanguageId::Cpp, "main.cpp", "int main() { return 0; }\n"),
            (LanguageId::Php, "index.php", "<?php $name = \"codify\"; ?>\n"),
            (LanguageId::Sql, "q.sql", "SELECT 'ok' FROM users WHERE id = 1;\n"),
            (LanguageId::Go, "main.go", "package main\nfunc main() { _ = \"ok\" }\n"),
            (LanguageId::Java, "Main.java", "class Main { String s = \"ok\"; }\n"),
            (LanguageId::Kotlin, "Main.kt", "fun main() { val s = \"ok\" }\n"),
            (LanguageId::Swift, "App.swift", "let s = \"ok\"\n"),
            (LanguageId::Dart, "main.dart", "void main() { final s = 'ok'; }\n"),
            (LanguageId::CSharp, "Program.cs", "class Program { string s = \"ok\"; }\n"),
            (LanguageId::Zig, "main.zig", "pub fn main() void { const x = 1; }\n"),
            (LanguageId::Nix, "flake.nix", "{ description = \"codify\"; }\n"),
            (LanguageId::Lua, "init.lua", "local msg = \"ok\"\n"),
            (LanguageId::Ruby, "app.rb", "def greet; 'ok'; end\n"),
            (LanguageId::Graphql, "schema.graphql", "type Query { hello: String }\n"),
            (LanguageId::Vue, "App.vue", "<template><div>ok</div></template>\n"),
            (LanguageId::Svelte, "App.svelte", "<script>let ok = true;</script>\n"),
            (LanguageId::Terraform, "main.tf", "resource \"null_resource\" \"app\" {}\n"),
            (LanguageId::Protobuf, "app.proto", "syntax = \"proto3\"; message Ping {}\n"),
            (LanguageId::Latex, "paper.tex", "\\section{Intro}\nHello\n"),
            (LanguageId::Plain, "go.mod", "module example.com/app\n\ngo 1.22\n"),
            (LanguageId::Plain, "data.csv", "name,value\ncodify,1\n"),
            (LanguageId::Plain, "ssh_config", "Host example\n    HostName example.com\n"),
        ];
        for (lang, file_name, code) in samples {
            let buffer = EditorBuffer::from_raw_text(code);
            let mut cache = DocumentHighlightCache::default();
            highlighter.ensure_highlighted_through(
                &mut cache,
                &buffer,
                lang,
                file_name,
                buffer.line_count(),
            );
            assert_ne!(
                cache.cached_syntax_index, highlighter.plain_text_index,
                "fell back to plain text for {lang:?} ({file_name})"
            );
            let has_spans = (0..buffer.line_count())
                .any(|line| !highlighter.line_spans(&cache, line).is_empty());
            assert!(has_spans, "missing spans for {lang:?} ({file_name})");
        }
    }

    #[test]
    fn highlights_markdown_elements() {
        let highlighter = SyntaxHighlighter::new();
        let sample = "\
# Heading

**bold** and *italic*

`inline code`

[Codify](https://github.com/kacpixcrf/codify)

> blockquote

- list item

---

```js
const msg = \"ok\";
```

```rust
fn main() { let s = \"ok\"; }
```
";
        let buffer = EditorBuffer::from_raw_text(sample);
        let mut cache = DocumentHighlightCache::default();
        highlighter.ensure_highlighted_through(
            &mut cache,
            &buffer,
            LanguageId::Markdown,
            "README.md",
            buffer.line_count(),
        );
        let p = palette();

        let heading_spans = highlighter.line_spans(&cache, 0);
        assert!(heading_spans.iter().all(|span| span.color == p.syntax_tag));

        let emphasis_spans = highlighter.line_spans(&cache, 2);
        assert!(emphasis_spans.iter().any(|span| span.color == p.syntax_function));
        assert!(emphasis_spans.iter().any(|span| span.color == p.syntax_keyword));

        let code_spans = highlighter.line_spans(&cache, 4);
        assert!(code_spans.iter().any(|span| span.color == p.syntax_string));

        let link_spans = highlighter.line_spans(&cache, 6);
        assert!(link_spans.iter().any(|span| span.color == p.syntax_type));
        assert!(link_spans.iter().any(|span| span.color == p.syntax_variable));

        let quote_spans = highlighter.line_spans(&cache, 8);
        assert!(quote_spans.iter().all(|span| span.color == p.syntax_comment));

        let list_spans = highlighter.line_spans(&cache, 10);
        assert!(list_spans.iter().any(|span| span.color == p.syntax_number));

        let separator_spans = highlighter.line_spans(&cache, 12);
        assert!(separator_spans.iter().all(|span| span.color == p.syntax_keyword));

        let js_fence_spans = highlighter.line_spans(&cache, 14);
        assert!(js_fence_spans.iter().any(|span| span.color == p.syntax_keyword));
        assert!(js_fence_spans.iter().any(|span| span.color == p.syntax_type));

        let js_line_spans = highlighter.line_spans(&cache, 15);
        assert!(js_line_spans.iter().any(|span| span.color == p.syntax_string));
        assert!(js_line_spans.iter().any(|span| span.color == p.syntax_tag));
        assert!(js_line_spans.iter().any(|span| span.color == p.text_primary));

        let rust_fence_spans = highlighter.line_spans(&cache, 18);
        assert!(rust_fence_spans.iter().any(|span| span.color == p.syntax_keyword));
        assert!(rust_fence_spans.iter().any(|span| span.color == p.syntax_type));

        let rust_line_spans = highlighter.line_spans(&cache, 19);
        assert!(rust_line_spans.iter().any(|span| span.color == p.syntax_tag));
        assert!(rust_line_spans.iter().any(|span| span.color == p.syntax_function));
        assert!(rust_line_spans.iter().any(|span| span.color == p.syntax_string));
        assert!(rust_line_spans.iter().any(|span| span.color == p.text_primary));
    }
}
