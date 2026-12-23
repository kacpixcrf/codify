use crate::models::search::{SearchMatchRange, SelectionRange};
use regex::RegexBuilder;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQueryOptions<'a> {
    pub query: &'a str,
    pub match_case: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub in_selection: bool,
    pub selection_scope: Option<SelectionRange>,
}

struct IncrementalCharMapper<'a> {
    text: &'a str,
    is_ascii: bool,
    last_byte: usize,
    last_char: usize,
}

impl<'a> IncrementalCharMapper<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            is_ascii: text.is_ascii(),
            last_byte: 0,
            last_char: 0,
        }
    }

    fn char_offset(&mut self, byte_idx: usize) -> usize {
        if self.is_ascii {
            return byte_idx;
        }
        if byte_idx < self.last_byte {
            return self.text[..byte_idx].chars().count();
        }
        if byte_idx > self.last_byte {
            self.last_char += self.text[self.last_byte..byte_idx].chars().count();
            self.last_byte = byte_idx;
        }
        self.last_char
    }
}

fn char_to_byte_offset(text: &str, target_char: usize) -> usize {
    text.char_indices()
        .nth(target_char)
        .map_or(text.len(), |(byte_idx, _)| byte_idx)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn check_whole_word_boundary(text: &str, byte_start: usize, byte_end: usize) -> bool {
    let left_is_word = text[..byte_start]
        .chars()
        .next_back()
        .is_some_and(is_word_char);
    let right_is_word = text[byte_end..]
        .chars()
        .next()
        .is_some_and(is_word_char);
    !left_is_word && !right_is_word
}

pub fn compute_matches(
    text: &str,
    opts: &SearchQueryOptions<'_>,
) -> Result<Vec<SearchMatchRange>, String> {
    if opts.query.is_empty() {
        return Ok(Vec::new());
    }

    let (scope_start_char, scope_byte_start, scoped) = if opts.in_selection {
        let total_chars = text.chars().count();
        match opts.selection_scope {
            Some(scope) if scope.end_char > scope.start_char => {
                let start_char = scope.start_char.min(total_chars);
                let end_char = scope.end_char.min(total_chars);
                let b_start = char_to_byte_offset(text, start_char);
                let b_end = char_to_byte_offset(text, end_char);
                (start_char, b_start, &text[b_start..b_end])
            }
            _ => return Ok(Vec::new()),
        }
    } else {
        (0, 0, text)
    };
    let mut char_mapper = IncrementalCharMapper::new(scoped);

    let pattern = if opts.use_regex {
        opts.query.to_owned()
    } else {
        regex::escape(opts.query)
    };

    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!opts.match_case)
        .multi_line(true)
        .build()
        .map_err(|err| err.to_string())?;

    let mut results = Vec::new();
    let mut search_from = 0usize;
    while search_from <= scoped.len() {
        let Some(matched) = regex.find_at(scoped, search_from) else {
            break;
        };
        let b_start = matched.start();
        let b_end = matched.end();
        if b_end == b_start {
            if search_from >= scoped.len() {
                break;
            }
            let next_char_len = scoped[search_from..]
                .chars()
                .next()
                .map_or(1, char::len_utf8);
            search_from += next_char_len;
            continue;
        }
        if !opts.whole_word
            || check_whole_word_boundary(
                text,
                scope_byte_start + b_start,
                scope_byte_start + b_end,
            )
        {
            let start_char = scope_start_char + char_mapper.char_offset(b_start);
            let end_char = scope_start_char + char_mapper.char_offset(b_end);
            results.push(SearchMatchRange {
                start_char,
                end_char,
            });
        }
        search_from = b_end;
    }

    Ok(results)
}

pub fn apply_preserve_case(original: &str, replacement: &str) -> String {
    if original.is_empty() || replacement.is_empty() {
        return replacement.to_owned();
    }
    let has_alpha = original.chars().any(char::is_alphabetic);
    if !has_alpha {
        return replacement.to_owned();
    }
    if original
        .chars()
        .all(|c| !c.is_alphabetic() || c.is_uppercase())
    {
        return replacement.to_uppercase();
    }
    if original
        .chars()
        .all(|c| !c.is_alphabetic() || c.is_lowercase())
    {
        return replacement.to_lowercase();
    }
    let first_is_upper = original
        .chars()
        .next()
        .is_some_and(char::is_uppercase);
    let rest_is_lower = original
        .chars()
        .skip(1)
        .all(|c| !c.is_alphabetic() || c.is_lowercase());
    if first_is_upper && rest_is_lower {
        let mut chars = replacement.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_uppercase(), chars.as_str().to_lowercase());
        }
    }
    replacement.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_case_whole_word_and_regex_matches() {
        let text = "const foo = fooBar + Foo;\n";
        let whole = compute_matches(
            text,
            &SearchQueryOptions {
                query: "foo",
                match_case: false,
                whole_word: true,
                use_regex: false,
                in_selection: false,
                selection_scope: None,
            },
        );
        assert_eq!(
            whole,
            Ok(vec![
                SearchMatchRange {
                    start_char: 6,
                    end_char: 9,
                },
                SearchMatchRange {
                    start_char: 21,
                    end_char: 24,
                },
            ])
        );

        let regex_matches = compute_matches(
            text,
            &SearchQueryOptions {
                query: r"foo\w*",
                match_case: true,
                whole_word: false,
                use_regex: true,
                in_selection: false,
                selection_scope: None,
            },
        );
        assert_eq!(
            regex_matches,
            Ok(vec![
                SearchMatchRange {
                    start_char: 6,
                    end_char: 9,
                },
                SearchMatchRange {
                    start_char: 12,
                    end_char: 18,
                },
            ])
        );
    }

    #[test]
    fn preserves_case_on_replacement() {
        assert_eq!(apply_preserve_case("FOO", "bar"), "BAR");
        assert_eq!(apply_preserve_case("Foo", "BAR"), "Bar");
        assert_eq!(apply_preserve_case("foo", "Bar"), "bar");
    }
}
