use crate::i18n::en;
use crate::models::editor::{FileIconKind, LanguageId};

fn extract_extension(file_name: &str) -> String {
    match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn is_env_file_name(lower_name: &str) -> bool {
    lower_name == ".env" || lower_name.starts_with(".env.")
}

fn is_dockerfile_name(lower_name: &str) -> bool {
    lower_name == "dockerfile" || lower_name.starts_with("dockerfile.")
}

fn is_makefile_name(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "makefile" | "gnumakefile" | "makefile.am" | "makefile.in"
    )
}

pub fn detect_language_from_file_name(file_name: &str) -> LanguageId {
    let lower_name = file_name.to_ascii_lowercase();
    if is_dockerfile_name(&lower_name) {
        return LanguageId::Dockerfile;
    }
    if lower_name == ".gitignore" || lower_name == ".gitattributes" || lower_name == ".gitconfig" {
        return LanguageId::Gitignore;
    }
    if is_env_file_name(&lower_name) {
        return LanguageId::Env;
    }
    if is_makefile_name(&lower_name) {
        return LanguageId::Makefile;
    }
    if lower_name == "cmakelists.txt" {
        return LanguageId::CMake;
    }
    if lower_name == "jenkinsfile" {
        return LanguageId::Groovy;
    }
    if lower_name == "gemfile" || lower_name == "rakefile" || lower_name == "vagrantfile" {
        return LanguageId::Ruby;
    }
    if lower_name == "nginx.conf" || lower_name == "mime.types" {
        return LanguageId::Nginx;
    }
    if lower_name == ".editorconfig" {
        return LanguageId::Ini;
    }
    if lower_name == "cargo.lock"
        || lower_name == "pipfile"
        || lower_name == "poetry.lock"
        || lower_name == "pdm.lock"
        || lower_name == "uv.lock"
    {
        return LanguageId::Toml;
    }
    match extract_extension(file_name).as_str() {
        "js" | "mjs" | "cjs" => LanguageId::Javascript,
        "jsx" => LanguageId::Jsx,
        "ts" | "mts" | "cts" => LanguageId::Typescript,
        "tsx" => LanguageId::Tsx,
        "json" => LanguageId::Json,
        "jsonc" => LanguageId::Jsonc,
        "html" | "htm" | "shtml" | "xhtml" => LanguageId::Html,
        "css" => LanguageId::Css,
        "scss" | "sass" => LanguageId::Scss,
        "less" => LanguageId::Less,
        "styl" | "stylus" => LanguageId::Stylus,
        "vue" => LanguageId::Vue,
        "svelte" | "svlt" => LanguageId::Svelte,
        "graphql" | "graphqls" | "gql" => LanguageId::Graphql,
        "xml" | "xsd" | "xslt" | "xaml" => LanguageId::Xml,
        "svg" => LanguageId::Svg,
        "md" | "markdown" | "mdx" | "mdown" | "markdn" => LanguageId::Markdown,
        "yaml" | "yml" => LanguageId::Yaml,
        "toml" | "tml" => LanguageId::Toml,
        "ini" | "cfg" | "inf" | "reg" | "desktop" => LanguageId::Ini,
        "sh" | "bash" | "zsh" | "ash" => LanguageId::Shell,
        "fish" => LanguageId::Fish,
        "env" => LanguageId::Env,
        "mk" | "mak" | "make" => LanguageId::Makefile,
        "cmake" => LanguageId::CMake,
        "diff" | "patch" => LanguageId::Diff,
        "bat" | "cmd" => LanguageId::Batch,
        "properties" => LanguageId::Properties,
        "dot" | "gv" => LanguageId::Dot,
        "conf" => LanguageId::Nginx,
        "tf" | "tfvars" | "hcl" => LanguageId::Terraform,
        "proto" | "protobuf" => LanguageId::Protobuf,
        "py" | "pyi" | "pyw" => LanguageId::Python,
        "rs" => LanguageId::Rust,
        "c" | "h" => LanguageId::C,
        "cpp" | "hpp" | "cc" | "cxx" | "hxx" | "inl" => LanguageId::Cpp,
        "m" => LanguageId::ObjectiveC,
        "mm" => LanguageId::Cpp,
        "php" | "phtml" => LanguageId::Php,
        "sql" | "ddl" | "dml" => LanguageId::Sql,
        "go" => LanguageId::Go,
        "java" => LanguageId::Java,
        "kt" | "kts" => LanguageId::Kotlin,
        "swift" => LanguageId::Swift,
        "dart" => LanguageId::Dart,
        "cs" | "csx" => LanguageId::CSharp,
        "fs" | "fsi" | "fsx" => LanguageId::FSharp,
        "zig" | "zon" => LanguageId::Zig,
        "nix" => LanguageId::Nix,
        "lua" => LanguageId::Lua,
        "rb" | "gemspec" | "rake" => LanguageId::Ruby,
        "pl" | "pm" => LanguageId::Perl,
        "groovy" | "gvy" | "gradle" => LanguageId::Groovy,
        "scala" | "sbt" | "sc" => LanguageId::Scala,
        "hs" | "lhs" => LanguageId::Haskell,
        "clj" | "cljc" | "cljs" | "edn" => LanguageId::Clojure,
        "erl" | "hrl" => LanguageId::Erlang,
        "ex" | "exs" => LanguageId::Elixir,
        "elm" => LanguageId::Elm,
        "ml" | "mli" => LanguageId::Ocaml,
        "pas" | "dpr" => LanguageId::Pascal,
        "lisp" | "cl" | "el" | "scm" | "lsp" => LanguageId::Lisp,
        "tcl" => LanguageId::Tcl,
        "as" => LanguageId::ActionScript,
        "applescript" => LanguageId::AppleScript,
        "jl" => LanguageId::Julia,
        "nim" | "nims" | "nimble" => LanguageId::Nim,
        "cr" => LanguageId::Crystal,
        "sol" => LanguageId::Solidity,
        "glsl" | "vert" | "frag" | "geom" | "comp" => LanguageId::Glsl,
        "wgsl" => LanguageId::Wgsl,
        "asm" | "nasm" | "yasm" => LanguageId::Assembly,
        "tex" | "ltx" | "sty" | "cls" => LanguageId::Latex,
        "bib" => LanguageId::Bibtex,
        "rst" | "rest" => LanguageId::Rst,
        "textile" => LanguageId::Textile,
        "adoc" | "asciidoc" => LanguageId::AsciiDoc,
        "typ" => LanguageId::Typst,
        "matlab" => LanguageId::Matlab,
        "r" => LanguageId::R,
        _ => LanguageId::Plain,
    }
}

pub fn detect_file_icon_kind(file_name: &str) -> FileIconKind {
    if file_name.to_ascii_lowercase().ends_with(".lock") {
        return FileIconKind::Generic;
    }
    match detect_language_from_file_name(file_name) {
        LanguageId::Javascript | LanguageId::Jsx | LanguageId::ActionScript => {
            FileIconKind::Javascript
        }
        LanguageId::Typescript | LanguageId::Tsx => FileIconKind::Typescript,
        LanguageId::Json | LanguageId::Jsonc => FileIconKind::Json,
        LanguageId::Html | LanguageId::Vue | LanguageId::Svelte => FileIconKind::Html,
        LanguageId::Css | LanguageId::Less | LanguageId::Stylus => FileIconKind::Css,
        LanguageId::Scss => FileIconKind::Scss,
        LanguageId::Xml => FileIconKind::Xml,
        LanguageId::Svg => FileIconKind::Svg,
        LanguageId::Markdown
        | LanguageId::Rst
        | LanguageId::Textile
        | LanguageId::AsciiDoc
        | LanguageId::Typst
        | LanguageId::Latex
        | LanguageId::Bibtex => FileIconKind::Markdown,
        LanguageId::Yaml => FileIconKind::Yaml,
        LanguageId::Toml => FileIconKind::Toml,
        LanguageId::Shell | LanguageId::Fish | LanguageId::Batch | LanguageId::Makefile => {
            FileIconKind::Shell
        }
        LanguageId::Env => FileIconKind::Env,
        LanguageId::Dockerfile => FileIconKind::Docker,
        LanguageId::Gitignore => FileIconKind::Git,
        LanguageId::Python => FileIconKind::Python,
        LanguageId::Rust => FileIconKind::Rust,
        LanguageId::C | LanguageId::ObjectiveC => FileIconKind::C,
        LanguageId::Cpp => FileIconKind::Cpp,
        LanguageId::Php => FileIconKind::Php,
        LanguageId::Sql => FileIconKind::Sql,
        LanguageId::Go => FileIconKind::Go,
        LanguageId::Java | LanguageId::Kotlin | LanguageId::Groovy | LanguageId::Scala => {
            FileIconKind::Java
        }
        LanguageId::CSharp | LanguageId::FSharp => FileIconKind::CSharp,
        LanguageId::Ini
        | LanguageId::CMake
        | LanguageId::Diff
        | LanguageId::Properties
        | LanguageId::Dot
        | LanguageId::Nginx
        | LanguageId::Terraform
        | LanguageId::Protobuf
        | LanguageId::Graphql
        | LanguageId::Swift
        | LanguageId::Dart
        | LanguageId::Zig
        | LanguageId::Nix
        | LanguageId::Lua
        | LanguageId::Ruby
        | LanguageId::Perl
        | LanguageId::Haskell
        | LanguageId::Clojure
        | LanguageId::Erlang
        | LanguageId::Elixir
        | LanguageId::Elm
        | LanguageId::Ocaml
        | LanguageId::Pascal
        | LanguageId::Lisp
        | LanguageId::Tcl
        | LanguageId::AppleScript
        | LanguageId::Julia
        | LanguageId::Nim
        | LanguageId::Crystal
        | LanguageId::Solidity
        | LanguageId::Glsl
        | LanguageId::Wgsl
        | LanguageId::Assembly
        | LanguageId::Matlab
        | LanguageId::R
        | LanguageId::Plain => FileIconKind::Generic,
    }
}

pub fn language_display_name(language: LanguageId) -> &'static str {
    match language {
        LanguageId::Plain => en::LANG_PLAIN,
        LanguageId::Javascript => en::LANG_JAVASCRIPT,
        LanguageId::Jsx => en::LANG_JSX,
        LanguageId::Typescript => en::LANG_TYPESCRIPT,
        LanguageId::Tsx => en::LANG_TSX,
        LanguageId::Json => en::LANG_JSON,
        LanguageId::Jsonc => en::LANG_JSONC,
        LanguageId::Html => en::LANG_HTML,
        LanguageId::Css => en::LANG_CSS,
        LanguageId::Scss => en::LANG_SCSS,
        LanguageId::Less => en::LANG_LESS,
        LanguageId::Stylus => en::LANG_STYLUS,
        LanguageId::Vue => en::LANG_VUE,
        LanguageId::Svelte => en::LANG_SVELTE,
        LanguageId::Graphql => en::LANG_GRAPHQL,
        LanguageId::Xml => en::LANG_XML,
        LanguageId::Svg => en::LANG_SVG,
        LanguageId::Markdown => en::LANG_MARKDOWN,
        LanguageId::Yaml => en::LANG_YAML,
        LanguageId::Toml => en::LANG_TOML,
        LanguageId::Ini => en::LANG_INI,
        LanguageId::Shell => en::LANG_SHELL,
        LanguageId::Fish => en::LANG_FISH,
        LanguageId::Env => en::LANG_ENV,
        LanguageId::Dockerfile => en::LANG_DOCKERFILE,
        LanguageId::Gitignore => en::LANG_GITIGNORE,
        LanguageId::Makefile => en::LANG_MAKEFILE,
        LanguageId::CMake => en::LANG_CMAKE,
        LanguageId::Diff => en::LANG_DIFF,
        LanguageId::Batch => en::LANG_BATCH,
        LanguageId::Properties => en::LANG_PROPERTIES,
        LanguageId::Dot => en::LANG_DOT,
        LanguageId::Nginx => en::LANG_NGINX,
        LanguageId::Terraform => en::LANG_TERRAFORM,
        LanguageId::Protobuf => en::LANG_PROTOBUF,
        LanguageId::Python => en::LANG_PYTHON,
        LanguageId::Rust => en::LANG_RUST,
        LanguageId::C => en::LANG_C,
        LanguageId::Cpp => en::LANG_CPP,
        LanguageId::ObjectiveC => en::LANG_OBJECTIVE_C,
        LanguageId::Php => en::LANG_PHP,
        LanguageId::Sql => en::LANG_SQL,
        LanguageId::Go => en::LANG_GO,
        LanguageId::Java => en::LANG_JAVA,
        LanguageId::Kotlin => en::LANG_KOTLIN,
        LanguageId::Swift => en::LANG_SWIFT,
        LanguageId::Dart => en::LANG_DART,
        LanguageId::CSharp => en::LANG_CSHARP,
        LanguageId::FSharp => en::LANG_FSHARP,
        LanguageId::Zig => en::LANG_ZIG,
        LanguageId::Nix => en::LANG_NIX,
        LanguageId::Lua => en::LANG_LUA,
        LanguageId::Ruby => en::LANG_RUBY,
        LanguageId::Perl => en::LANG_PERL,
        LanguageId::Groovy => en::LANG_GROOVY,
        LanguageId::Scala => en::LANG_SCALA,
        LanguageId::Haskell => en::LANG_HASKELL,
        LanguageId::Clojure => en::LANG_CLOJURE,
        LanguageId::Erlang => en::LANG_ERLANG,
        LanguageId::Elixir => en::LANG_ELIXIR,
        LanguageId::Elm => en::LANG_ELM,
        LanguageId::Ocaml => en::LANG_OCAML,
        LanguageId::Pascal => en::LANG_PASCAL,
        LanguageId::Lisp => en::LANG_LISP,
        LanguageId::Tcl => en::LANG_TCL,
        LanguageId::ActionScript => en::LANG_ACTIONSCRIPT,
        LanguageId::AppleScript => en::LANG_APPLESCRIPT,
        LanguageId::Julia => en::LANG_JULIA,
        LanguageId::Nim => en::LANG_NIM,
        LanguageId::Crystal => en::LANG_CRYSTAL,
        LanguageId::Solidity => en::LANG_SOLIDITY,
        LanguageId::Glsl => en::LANG_GLSL,
        LanguageId::Wgsl => en::LANG_WGSL,
        LanguageId::Assembly => en::LANG_ASSEMBLY,
        LanguageId::Latex => en::LANG_LATEX,
        LanguageId::Bibtex => en::LANG_BIBTEX,
        LanguageId::Rst => en::LANG_RST,
        LanguageId::Textile => en::LANG_TEXTILE,
        LanguageId::AsciiDoc => en::LANG_ASCIIDOC,
        LanguageId::Typst => en::LANG_TYPST,
        LanguageId::Matlab => en::LANG_MATLAB,
        LanguageId::R => en::LANG_R,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages_and_icons_for_all_supported_formats() {
        let cases = [
            ("style.scss", LanguageId::Scss, FileIconKind::Scss),
            ("theme.sass", LanguageId::Scss, FileIconKind::Scss),
            ("theme.less", LanguageId::Less, FileIconKind::Css),
            ("App.vue", LanguageId::Vue, FileIconKind::Html),
            ("App.svelte", LanguageId::Svelte, FileIconKind::Html),
            ("schema.graphql", LanguageId::Graphql, FileIconKind::Generic),
            ("settings.jsonc", LanguageId::Jsonc, FileIconKind::Json),
            ("pom.xml", LanguageId::Xml, FileIconKind::Xml),
            ("logo.svg", LanguageId::Svg, FileIconKind::Svg),
            ("config.yaml", LanguageId::Yaml, FileIconKind::Yaml),
            ("docker-compose.yml", LanguageId::Yaml, FileIconKind::Yaml),
            ("Cargo.toml", LanguageId::Toml, FileIconKind::Toml),
            ("Cargo.lock", LanguageId::Toml, FileIconKind::Generic),
            ("poetry.lock", LanguageId::Toml, FileIconKind::Generic),
            ("app.ini", LanguageId::Ini, FileIconKind::Generic),
            (".editorconfig", LanguageId::Ini, FileIconKind::Generic),
            ("build.sh", LanguageId::Shell, FileIconKind::Shell),
            ("init.bash", LanguageId::Shell, FileIconKind::Shell),
            ("prompt.zsh", LanguageId::Shell, FileIconKind::Shell),
            ("config.fish", LanguageId::Fish, FileIconKind::Shell),
            (".env", LanguageId::Env, FileIconKind::Env),
            (".env.local", LanguageId::Env, FileIconKind::Env),
            (".env.production", LanguageId::Env, FileIconKind::Env),
            ("Dockerfile", LanguageId::Dockerfile, FileIconKind::Docker),
            ("dockerfile.dev", LanguageId::Dockerfile, FileIconKind::Docker),
            (".gitignore", LanguageId::Gitignore, FileIconKind::Git),
            (".gitconfig", LanguageId::Gitignore, FileIconKind::Git),
            ("Makefile", LanguageId::Makefile, FileIconKind::Shell),
            ("CMakeLists.txt", LanguageId::CMake, FileIconKind::Generic),
            ("changes.diff", LanguageId::Diff, FileIconKind::Generic),
            ("run.bat", LanguageId::Batch, FileIconKind::Shell),
            ("app.properties", LanguageId::Properties, FileIconKind::Generic),
            ("graph.dot", LanguageId::Dot, FileIconKind::Generic),
            ("nginx.conf", LanguageId::Nginx, FileIconKind::Generic),
            ("main.tf", LanguageId::Terraform, FileIconKind::Generic),
            ("service.proto", LanguageId::Protobuf, FileIconKind::Generic),
            ("main.py", LanguageId::Python, FileIconKind::Python),
            ("lib.rs", LanguageId::Rust, FileIconKind::Rust),
            ("main.c", LanguageId::C, FileIconKind::C),
            ("header.h", LanguageId::C, FileIconKind::C),
            ("engine.cpp", LanguageId::Cpp, FileIconKind::Cpp),
            ("engine.hpp", LanguageId::Cpp, FileIconKind::Cpp),
            ("engine.cc", LanguageId::Cpp, FileIconKind::Cpp),
            ("engine.cxx", LanguageId::Cpp, FileIconKind::Cpp),
            ("App.m", LanguageId::ObjectiveC, FileIconKind::C),
            ("index.php", LanguageId::Php, FileIconKind::Php),
            ("schema.sql", LanguageId::Sql, FileIconKind::Sql),
            ("server.go", LanguageId::Go, FileIconKind::Go),
            ("Main.java", LanguageId::Java, FileIconKind::Java),
            ("Main.kt", LanguageId::Kotlin, FileIconKind::Java),
            ("App.swift", LanguageId::Swift, FileIconKind::Generic),
            ("main.dart", LanguageId::Dart, FileIconKind::Generic),
            ("Program.cs", LanguageId::CSharp, FileIconKind::CSharp),
            ("Program.fs", LanguageId::FSharp, FileIconKind::CSharp),
            ("main.zig", LanguageId::Zig, FileIconKind::Generic),
            ("flake.nix", LanguageId::Nix, FileIconKind::Generic),
            ("init.lua", LanguageId::Lua, FileIconKind::Generic),
            ("Gemfile", LanguageId::Ruby, FileIconKind::Generic),
            ("script.pl", LanguageId::Perl, FileIconKind::Generic),
            ("Jenkinsfile", LanguageId::Groovy, FileIconKind::Java),
            ("build.sbt", LanguageId::Scala, FileIconKind::Java),
            ("Main.hs", LanguageId::Haskell, FileIconKind::Generic),
            ("core.clj", LanguageId::Clojure, FileIconKind::Generic),
            ("server.erl", LanguageId::Erlang, FileIconKind::Generic),
            ("mix.exs", LanguageId::Elixir, FileIconKind::Generic),
            ("Main.elm", LanguageId::Elm, FileIconKind::Generic),
            ("main.ml", LanguageId::Ocaml, FileIconKind::Generic),
            ("unit.pas", LanguageId::Pascal, FileIconKind::Generic),
            ("init.lisp", LanguageId::Lisp, FileIconKind::Generic),
            ("paper.tex", LanguageId::Latex, FileIconKind::Markdown),
            ("refs.bib", LanguageId::Bibtex, FileIconKind::Markdown),
            ("guide.rst", LanguageId::Rst, FileIconKind::Markdown),
            ("doc.adoc", LanguageId::AsciiDoc, FileIconKind::Markdown),
            ("main.typ", LanguageId::Typst, FileIconKind::Markdown),
            ("shader.glsl", LanguageId::Glsl, FileIconKind::Generic),
            ("shader.wgsl", LanguageId::Wgsl, FileIconKind::Generic),
            ("notes.txt", LanguageId::Plain, FileIconKind::Generic),
        ];
        for (name, expected_lang, expected_icon) in cases {
            assert_eq!(detect_language_from_file_name(name), expected_lang, "{name}");
            assert_eq!(detect_file_icon_kind(name), expected_icon, "{name}");
        }
    }
}
