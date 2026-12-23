use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;

use crate::constants::filesystem::{
    BINARY_PROBE_BYTES, IGNORED_ENTRY_NAMES, SEARCH_MAX_FILE_BYTES, SEARCH_MAX_FILES,
    SEARCH_MAX_RESULTS, WATCHER_IGNORED_DIRS,
};
use crate::models::workspace_search::{
    GlobalSearchMatch, QuickOpenEntry, WorkspaceSearchEvent,
};

pub fn is_ignored_dir_name(name: &str) -> bool {
    WATCHER_IGNORED_DIRS.contains(&name) || IGNORED_ENTRY_NAMES.contains(&name)
}

pub fn is_ignored_file_name(name: &str) -> bool {
    IGNORED_ENTRY_NAMES.contains(&name)
}

pub fn should_ignore_path(root: &Path, path: &Path) -> bool {
    let relative = path.strip_prefix(root).unwrap_or(path);
    for component in relative.components() {
        let name = component.as_os_str().to_string_lossy();
        if WATCHER_IGNORED_DIRS.contains(&name.as_ref())
            || IGNORED_ENTRY_NAMES.contains(&name.as_ref())
        {
            return true;
        }
    }
    false
}

fn collect_workspace_files(
    root: &Path,
    current: &Path,
    cancel: &AtomicBool,
    out: &mut Vec<QuickOpenEntry>,
) {
    if cancel.load(Ordering::Relaxed) || out.len() >= SEARCH_MAX_FILES {
        return;
    }
    let Ok(read_dir) = fs::read_dir(current) else {
        return;
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in read_dir.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if !is_ignored_dir_name(&file_name) {
                dirs.push(path);
            }
        } else if file_type.is_file() && !is_ignored_file_name(&file_name) {
            files.push((path, file_name));
        }
    }
    dirs.sort();
    files.sort_by_key(|a| a.1.to_lowercase());

    for (path, name) in files {
        if out.len() >= SEARCH_MAX_FILES || cancel.load(Ordering::Relaxed) {
            return;
        }
        let rel_path = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(QuickOpenEntry {
            path: path.to_string_lossy().into_owned(),
            rel_path,
            name,
        });
    }

    for dir in dirs {
        if out.len() >= SEARCH_MAX_FILES || cancel.load(Ordering::Relaxed) {
            return;
        }
        collect_workspace_files(root, &dir, cancel, out);
    }
}

pub fn index_workspace_files(root_path: &str, cancel: &AtomicBool) -> Vec<QuickOpenEntry> {
    let root = Path::new(root_path);
    let mut entries = Vec::new();
    collect_workspace_files(root, root, cancel, &mut entries);
    entries.sort_by_key(|a| a.rel_path.to_lowercase());
    entries
}

pub fn spawn_quick_open_index(
    tx: Sender<WorkspaceSearchEvent>,
    ctx: egui::Context,
    root_path: String,
    request_id: u64,
    cancel: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let entries = index_workspace_files(&root_path, &cancel);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let _ = tx.send(WorkspaceSearchEvent::QuickOpenIndexed {
            request_id,
            entries,
        });
        ctx.request_repaint();
    });
}

fn fuzzy_subsequence_score(query_lower: &[char], target_lower: &str) -> Option<i64> {
    if query_lower.is_empty() {
        return Some(0);
    }
    let mut q_idx = 0usize;
    let mut score = 0i64;
    let mut prev_match_idx: Option<usize> = None;
    let mut first_match_idx: Option<usize> = None;
    let mut prev_char: Option<char> = None;

    for (t_idx, ch) in target_lower.chars().enumerate() {
        if q_idx < query_lower.len() && ch == query_lower[q_idx] {
            if first_match_idx.is_none() {
                first_match_idx = Some(t_idx);
            }
            score += 8;
            if let Some(prev) = prev_match_idx {
                if t_idx == prev + 1 {
                    score += 16;
                } else {
                    score -= (t_idx - prev).min(16) as i64;
                }
            }
            if t_idx == 0
                || matches!(prev_char, Some('/' | '\\' | '_' | '-' | '.' | ' '))
            {
                score += 8;
            }
            prev_match_idx = Some(t_idx);
            q_idx += 1;
        }
        prev_char = Some(ch);
    }

    if q_idx != query_lower.len() {
        return None;
    }
    if let Some(first) = first_match_idx {
        score -= first.min(32) as i64;
    }
    Some(score)
}

pub fn score_quick_open_entry(entry: &QuickOpenEntry, query: &str) -> Option<i64> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(-(entry.rel_path.len() as i64));
    }
    let q_lower_str = trimmed.to_lowercase();
    let q_chars: Vec<char> = q_lower_str.chars().collect();
    let name_lower = entry.name.to_lowercase();
    let rel_lower = entry.rel_path.to_lowercase();

    let name_score = fuzzy_subsequence_score(&q_chars, &name_lower).map(|s| {
        let bonus = if name_lower == q_lower_str {
            256
        } else if name_lower.starts_with(&q_lower_str) {
            128
        } else if name_lower.contains(&q_lower_str) {
            64
        } else {
            32
        };
        s + bonus - entry.rel_path.len() as i64
    });

    let rel_score = fuzzy_subsequence_score(&q_chars, &rel_lower).map(|s| {
        let bonus = if rel_lower.contains(&q_lower_str) {
            16
        } else {
            0
        };
        s + bonus - entry.rel_path.len() as i64
    });

    match (name_score, rel_score) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub fn filter_quick_open_entries(entries: &[QuickOpenEntry], query: &str) -> Vec<usize> {
    let mut scored: Vec<(i64, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| score_quick_open_entry(entry, query).map(|s| (s, idx)))
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| entries[a.1].rel_path.len().cmp(&entries[b.1].rel_path.len()))
            .then_with(|| entries[a.1].rel_path.cmp(&entries[b.1].rel_path))
    });
    scored.into_iter().map(|(_, idx)| idx).collect()
}

fn is_probably_binary(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return true;
    };
    let mut probe = vec![0u8; BINARY_PROBE_BYTES];
    let Ok(read) = file.read(&mut probe) else {
        return true;
    };
    probe[..read].contains(&0)
}

fn find_literal_match_in_line(
    line: &str,
    needle: &str,
    needle_lower: &str,
    case_sensitive: bool,
) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return None;
    }
    if case_sensitive {
        let byte_idx = line.find(needle)?;
        let start_char = line[..byte_idx].chars().count();
        let len_char = needle.chars().count();
        Some((start_char, len_char))
    } else {
        let line_lower = line.to_lowercase();
        let byte_idx = line_lower.find(needle_lower)?;
        let start_char = line_lower[..byte_idx].chars().count();
        let len_char = needle_lower.chars().count();
        Some((start_char, len_char))
    }
}

pub fn search_workspace_text(
    root_path: &str,
    query: &str,
    case_sensitive: bool,
    cancel: &AtomicBool,
) -> (Vec<GlobalSearchMatch>, bool) {
    let needle = query;
    if needle.is_empty() {
        return (Vec::new(), false);
    }
    let needle_lower = needle.to_lowercase();
    let files = index_workspace_files(root_path, cancel);
    let mut matches = Vec::new();
    let mut truncated = false;

    for entry in files {
        if cancel.load(Ordering::Relaxed) {
            return (Vec::new(), false);
        }
        let path = Path::new(&entry.path);
        let Ok(meta) = fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() || meta.len() > SEARCH_MAX_FILE_BYTES || is_probably_binary(path) {
            continue;
        }
        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        for (line_idx, raw_line) in content.lines().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return (Vec::new(), false);
            }
            let line = raw_line.trim_end_matches('\r');
            if let Some((match_start_char, match_len_char)) =
                find_literal_match_in_line(line, needle, &needle_lower, case_sensitive)
            {
                if matches.len() >= SEARCH_MAX_RESULTS {
                    truncated = true;
                    return (matches, truncated);
                }
                let trimmed_preview: String = line.chars().take(256).collect();
                matches.push(GlobalSearchMatch {
                    path: entry.path.clone(),
                    rel_path: entry.rel_path.clone(),
                    line_1_based: line_idx + 1,
                    col_1_based: match_start_char + 1,
                    line_preview: trimmed_preview,
                    match_start_char,
                    match_len_char,
                });
            }
        }
    }

    (matches, truncated)
}

pub fn spawn_global_search(
    tx: Sender<WorkspaceSearchEvent>,
    ctx: egui::Context,
    root_path: String,
    query: String,
    case_sensitive: bool,
    request_id: u64,
    cancel: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let (matches, truncated) =
            search_workspace_text(&root_path, &query, case_sensitive, &cancel);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let _ = tx.send(WorkspaceSearchEvent::GlobalSearchFinished {
            request_id,
            matches,
            truncated,
        });
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn ignores_configured_directories_and_files() {
        let root = Path::new("/workspace");
        assert!(should_ignore_path(root, Path::new("/workspace/.git/config")));
        assert!(should_ignore_path(root, Path::new("/workspace/target/debug/app")));
        assert!(should_ignore_path(root, Path::new("/workspace/node_modules/pkg/index.js")));
        assert!(should_ignore_path(root, Path::new("/workspace/.DS_Store")));
        assert!(!should_ignore_path(root, Path::new("/workspace/src/main.rs")));
    }

    #[test]
    fn scores_and_filters_quick_open_entries_by_relevance() {
        let entries = vec![
            QuickOpenEntry {
                path: "/root/src/utils/deep_main_helper.rs".to_owned(),
                rel_path: "src/utils/deep_main_helper.rs".to_owned(),
                name: "deep_main_helper.rs".to_owned(),
            },
            QuickOpenEntry {
                path: "/root/src/main.rs".to_owned(),
                rel_path: "src/main.rs".to_owned(),
                name: "main.rs".to_owned(),
            },
            QuickOpenEntry {
                path: "/root/src/other.rs".to_owned(),
                rel_path: "src/other.rs".to_owned(),
                name: "other.rs".to_owned(),
            },
        ];

        let filtered = filter_quick_open_entries(&entries, "main.rs");
        assert_eq!(filtered.first().copied(), Some(1));
        assert!(!filtered.contains(&2));

        let fuzzy = filter_quick_open_entries(&entries, "main");
        assert_eq!(fuzzy.first().copied(), Some(1));
        assert!(fuzzy.contains(&0));
        assert!(!fuzzy.contains(&2));
    }

    #[test]
    fn searches_workspace_text_with_case_sensitivity_and_cancel() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("codify_ws_search_{nanos}"));
        let ignored = root.join("node_modules");
        assert!(fs::create_dir_all(&ignored).is_ok());
        assert!(fs::write(root.join("alpha.txt"), "Hello world\nhello again\n").is_ok());
        assert!(fs::write(ignored.join("skip.txt"), "Hello ignored\n").is_ok());

        let root_str = root.to_string_lossy().into_owned();
        let cancel = AtomicBool::new(false);

        let (ci_matches, ci_truncated) =
            search_workspace_text(&root_str, "hello", false, &cancel);
        assert!(!ci_truncated);
        assert_eq!(ci_matches.len(), 2);
        assert_eq!(ci_matches[0].line_1_based, 1);
        assert_eq!(ci_matches[1].line_1_based, 2);

        let (cs_matches, cs_truncated) =
            search_workspace_text(&root_str, "Hello", true, &cancel);
        assert!(!cs_truncated);
        assert_eq!(cs_matches.len(), 1);
        assert_eq!(cs_matches[0].line_1_based, 1);
        assert_eq!(cs_matches[0].col_1_based, 1);

        let cancelled = AtomicBool::new(true);
        let (none, _) = search_workspace_text(&root_str, "hello", false, &cancelled);
        assert!(none.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
