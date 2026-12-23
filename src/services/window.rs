use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use directories::ProjectDirs;

use crate::constants::session::{
    EXIT_SIGNAL_FILE_NAME, EXIT_SIGNAL_POLL_INTERVAL_MS, SESSION_APPLICATION, SESSION_ORGANIZATION,
    SESSION_QUALIFIER,
};
use crate::error::AppError;

pub const CLI_FLAG_NEW_WINDOW: &str = "--new-window";

pub fn spawn_new_window() -> Result<(), AppError> {
    let exe_path = std::env::current_exe()?;
    Command::new(exe_path).arg(CLI_FLAG_NEW_WINDOW).spawn()?;
    Ok(())
}

pub fn launched_as_fresh_window() -> bool {
    std::env::args_os()
        .skip(1)
        .take_while(|arg| arg != "--")
        .any(|arg| arg == CLI_FLAG_NEW_WINDOW)
}

pub fn collect_launch_file_paths() -> Vec<PathBuf> {
    let cwd = std::env::current_dir().ok();
    parse_launch_file_paths(std::env::args_os().skip(1), cwd.as_deref())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_bytes(raw: &str) -> Vec<u8> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b'%'
            && idx + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_value(bytes[idx + 1]), hex_value(bytes[idx + 2]))
        {
            out.push((hi << 4) | lo);
            idx += 3;
            continue;
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    out
}

pub(crate) fn decode_file_uri_path(raw: &str) -> Option<PathBuf> {
    let rest = raw.strip_prefix("file://")?;
    let without_host = rest.strip_prefix("localhost/").map_or(rest, |tail| {
        if tail.starts_with('/') { tail } else { &rest["localhost".len()..] }
    });
    let decoded = String::from_utf8(percent_decode_bytes(without_host)).ok()?;

    if cfg!(target_os = "windows") {
        let stripped = decoded.strip_prefix('/').unwrap_or(&decoded);
        let bytes = stripped.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Some(PathBuf::from(stripped));
        }
        if !decoded.starts_with('/') {
            return Some(PathBuf::from(format!("\\\\{decoded}")));
        }
        return Some(PathBuf::from(stripped));
    }

    Some(PathBuf::from(decoded))
}

fn normalize_launch_arg(arg: &OsString, cwd: Option<&Path>) -> Option<PathBuf> {
    let candidate = if let Some(text) = arg.to_str()
        && let Some(uri_path) = decode_file_uri_path(text)
    {
        uri_path
    } else {
        PathBuf::from(arg)
    };

    let resolved = if candidate.is_absolute() {
        candidate
    } else {
        cwd?.join(candidate)
    };

    if !resolved.is_file() {
        return None;
    }

    Some(fs::canonicalize(&resolved).unwrap_or(resolved))
}

fn parse_launch_file_paths(
    args: impl IntoIterator<Item = OsString>,
    cwd: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut accept_flags = true;

    for arg in args {
        if accept_flags {
            if arg == "--" {
                accept_flags = false;
                continue;
            }
            if arg
                .to_str()
                .is_some_and(|text| text.starts_with('-') && text.len() > 1)
            {
                continue;
            }
        }

        if let Some(resolved) = normalize_launch_arg(&arg, cwd)
            && !paths.contains(&resolved)
        {
            paths.push(resolved);
        }
    }

    paths
}

fn current_epoch_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

fn resolve_exit_signal_path() -> Result<PathBuf, AppError> {
    let project_dirs =
        ProjectDirs::from(SESSION_QUALIFIER, SESSION_ORGANIZATION, SESSION_APPLICATION)
            .ok_or_else(|| {
                AppError::PathResolution("Could not determine runtime directory".to_string())
            })?;
    Ok(project_dirs.data_local_dir().join(EXIT_SIGNAL_FILE_NAME))
}

pub fn broadcast_exit_signal() -> Result<(), AppError> {
    let signal_path = resolve_exit_signal_path()?;
    write_exit_signal_to_path(&signal_path, current_epoch_nanos())
}

fn write_exit_signal_to_path(signal_path: &Path, timestamp_nanos: u128) -> Result<(), AppError> {
    if let Some(parent) = signal_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(signal_path, timestamp_nanos.to_string())?;
    Ok(())
}

fn read_exit_signal_from_path(signal_path: &Path) -> Option<u128> {
    let raw = fs::read_to_string(signal_path).ok()?;
    raw.trim().parse::<u128>().ok()
}

fn signal_is_newer_than(signal_path: &Path, startup_nanos: u128) -> bool {
    read_exit_signal_from_path(signal_path)
        .is_some_and(|signal_nanos| signal_nanos > startup_nanos)
}

pub struct ExitSignalWatcher {
    stop_flag: Arc<AtomicBool>,
    exit_signaled: Arc<AtomicBool>,
    handled: bool,
    thread: Option<JoinHandle<()>>,
}

impl ExitSignalWatcher {
    pub fn start(ctx: egui::Context) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let exit_signaled = Arc::new(AtomicBool::new(false));
        let startup_nanos = current_epoch_nanos();

        let thread = resolve_exit_signal_path().ok().map(|signal_path| {
            let stop_ref = Arc::clone(&stop_flag);
            let exit_ref = Arc::clone(&exit_signaled);
            thread::spawn(move || {
                let poll_interval = Duration::from_millis(EXIT_SIGNAL_POLL_INTERVAL_MS);
                while !stop_ref.load(Ordering::Relaxed) {
                    if signal_is_newer_than(&signal_path, startup_nanos) {
                        exit_ref.store(true, Ordering::Release);
                        ctx.request_repaint();
                        break;
                    }
                    thread::sleep(poll_interval);
                }
            })
        });

        Self {
            stop_flag,
            exit_signaled,
            handled: false,
            thread,
        }
    }

    pub fn take_external_exit_request(&mut self) -> bool {
        if self.handled {
            return false;
        }
        if self.exit_signaled.load(Ordering::Acquire) {
            self.handled = true;
            return true;
        }
        false
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ExitSignalWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_signal_triggers_only_when_newer_than_startup() {
        let test_dir =
            std::env::temp_dir().join(format!("codify_exit_signal_test_{}", std::process::id()));
        let signal_path = test_dir.join("exit_signal");
        let startup_nanos = 1_000_000_u128;

        let _ = fs::remove_dir_all(&test_dir);

        assert!(!signal_is_newer_than(&signal_path, startup_nanos));

        assert!(write_exit_signal_to_path(&signal_path, 900_000).is_ok());
        assert!(!signal_is_newer_than(&signal_path, startup_nanos));

        assert!(write_exit_signal_to_path(&signal_path, startup_nanos).is_ok());
        assert!(!signal_is_newer_than(&signal_path, startup_nanos));

        assert!(write_exit_signal_to_path(&signal_path, startup_nanos + 1).is_ok());
        assert!(signal_is_newer_than(&signal_path, startup_nanos));

        let _ = fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn parses_launch_file_paths_skipping_flags_and_decoding_uris() {
        let test_dir =
            std::env::temp_dir().join(format!("codify_launch_args_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&test_dir);
        assert!(fs::create_dir_all(&test_dir).is_ok());

        let file_a = test_dir.join("main.rs");
        let file_spaced = test_dir.join("hello world.js");
        let file_dash = test_dir.join("-note.txt");
        assert!(fs::write(&file_a, "fn main() {}").is_ok());
        assert!(fs::write(&file_spaced, "console.log(1);").is_ok());
        assert!(fs::write(&file_dash, "dash").is_ok());

        let spaced_uri = format!(
            "file://{}/hello%20world.js",
            test_dir.to_string_lossy().replace('\\', "/")
        );
        let args = vec![
            OsString::from(CLI_FLAG_NEW_WINDOW),
            OsString::from("main.rs"),
            OsString::from(spaced_uri),
            OsString::from(file_a.as_os_str()),
            OsString::from("missing.rs"),
            OsString::from(&test_dir),
            OsString::from("--"),
            OsString::from("-note.txt"),
        ];

        let parsed = parse_launch_file_paths(args, Some(&test_dir));
        let expected = vec![
            fs::canonicalize(&file_a).unwrap_or(file_a),
            fs::canonicalize(&file_spaced).unwrap_or(file_spaced),
            fs::canonicalize(&file_dash).unwrap_or(file_dash),
        ];
        assert_eq!(parsed, expected);

        let _ = fs::remove_dir_all(&test_dir);
    }
}
