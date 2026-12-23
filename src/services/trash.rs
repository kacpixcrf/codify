use std::fs;
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::models::filesystem::TrashedEntry;
use crate::services::file_ops::copy_recursive;

pub fn move_to_trash(path: &Path) -> Result<TrashedEntry, AppError> {
    if !path.exists() {
        return Err(AppError::NotFound(path.to_string_lossy().into_owned()));
    }
    move_to_trash_impl(path)
}

pub fn restore_from_trash(entry: &TrashedEntry) -> Result<PathBuf, AppError> {
    let original = PathBuf::from(&entry.original_path);
    if original.exists() {
        return Err(AppError::AlreadyExists(entry.original_path.clone()));
    }
    if let Some(parent) = original.parent() {
        fs::create_dir_all(parent)?;
    }
    restore_from_trash_impl(entry, &original)?;
    Ok(original)
}

fn move_path_back(source: &Path, destination: &Path) -> Result<(), AppError> {
    if fs::rename(source, destination).is_ok() {
        return Ok(());
    }
    copy_recursive(source, destination)?;
    if source.is_dir() {
        fs::remove_dir_all(source)?;
    } else {
        fs::remove_file(source)?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn resolve_xdg_trash_dir() -> Result<PathBuf, AppError> {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(data_home) if !data_home.is_empty() => Ok(PathBuf::from(data_home).join("Trash")),
        _ => {
            let home = std::env::var_os("HOME").ok_or_else(|| {
                AppError::PathResolution("HOME environment variable is missing".to_string())
            })?;
            Ok(PathBuf::from(home).join(".local").join("share").join("Trash"))
        }
    }
}

#[cfg(target_os = "linux")]
fn move_to_trash_impl(path: &Path) -> Result<TrashedEntry, AppError> {
    let trash_dir = resolve_xdg_trash_dir()?;
    move_to_trash_in_dir(path, &trash_dir)
}

#[cfg(target_os = "linux")]
fn move_to_trash_in_dir(path: &Path, trash_dir: &Path) -> Result<TrashedEntry, AppError> {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    let canonical = fs::canonicalize(path)?;
    const EXDEV_ERRNO: i32 = 18;
    const SECONDS_PER_DAY: u64 = 86_400;

    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let file_name = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::InvalidName(canonical.to_string_lossy().into_owned()))?;

    let (stem, ext) = match file_name.rfind('.') {
        Some(dot) if dot > 0 => (&file_name[..dot], &file_name[dot..]),
        _ => (file_name, ""),
    };

    let encoded_path = percent_encode_trash_path(&canonical);
    let deletion_date = format_trash_utc_date(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        SECONDS_PER_DAY,
    );

    let mut counter: u32 = 0;
    loop {
        let candidate_name = if counter == 0 {
            file_name.to_string()
        } else {
            format!("{stem}.{counter}{ext}")
        };
        let info_path = info_dir.join(format!("{candidate_name}.trashinfo"));
        let dest_path = files_dir.join(&candidate_name);

        if dest_path.exists() {
            counter = counter.saturating_add(1);
            continue;
        }

        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info_path)
        {
            Ok(mut info_file) => {
                let info_content =
                    format!("[Trash Info]\nPath={encoded_path}\nDeletionDate={deletion_date}\n");
                if let Err(err) = info_file.write_all(info_content.as_bytes()) {
                    let _ = fs::remove_file(&info_path);
                    return Err(AppError::Io(err));
                }
                match fs::rename(&canonical, &dest_path) {
                    Ok(()) => {
                        return Ok(TrashedEntry {
                            original_path: canonical.to_string_lossy().into_owned(),
                            trash_file_path: Some(dest_path.to_string_lossy().into_owned()),
                            trash_info_path: Some(info_path.to_string_lossy().into_owned()),
                        });
                    }
                    Err(err) => {
                        let _ = fs::remove_file(&info_path);
                        let src_dev = fs::symlink_metadata(&canonical).map(|m| m.dev()).ok();
                        let dst_dev = fs::metadata(&files_dir).map(|m| m.dev()).ok();
                        if err.raw_os_error() == Some(EXDEV_ERRNO)
                            || (src_dev.is_some() && src_dev != dst_dev)
                        {
                            let output =
                                Command::new("gio").arg("trash").arg(&canonical).output()?;
                            if output.status.success() {
                                return Ok(TrashedEntry {
                                    original_path: canonical.to_string_lossy().into_owned(),
                                    trash_file_path: None,
                                    trash_info_path: None,
                                });
                            }
                            let stderr =
                                String::from_utf8_lossy(&output.stderr).trim().to_string();
                            return Err(AppError::ExternalCommandFailed(if stderr.is_empty() {
                                "Failed to move item to Trash".to_string()
                            } else {
                                stderr
                            }));
                        }
                        return Err(AppError::Io(err));
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                counter = counter.saturating_add(1);
            }
            Err(err) => return Err(AppError::Io(err)),
        }
    }
}

#[cfg(target_os = "linux")]
fn restore_from_trash_impl(entry: &TrashedEntry, original: &Path) -> Result<(), AppError> {
    use std::process::Command;

    if let Some(trash_file) = &entry.trash_file_path {
        let trash_path = PathBuf::from(trash_file);
        if !trash_path.exists() {
            return Err(AppError::NotFound(trash_file.clone()));
        }
        move_path_back(&trash_path, original)?;
        if let Some(trash_info) = &entry.trash_info_path {
            let _ = fs::remove_file(trash_info);
        }
        return Ok(());
    }

    let list_output = Command::new("gio").args(["trash", "--list"]).output()?;
    if !list_output.status.success() {
        let stderr = String::from_utf8_lossy(&list_output.stderr)
            .trim()
            .to_string();
        return Err(AppError::ExternalCommandFailed(if stderr.is_empty() {
            "Failed to inspect Trash".to_string()
        } else {
            stderr
        }));
    }

    let listing = String::from_utf8_lossy(&list_output.stdout);
    let matched_uri = listing.lines().rev().find_map(|line| {
        let (uri, orig_path) = line.split_once('\t')?;
        if orig_path.trim_end() == entry.original_path {
            Some(uri.to_string())
        } else {
            None
        }
    });

    let Some(trash_uri) = matched_uri else {
        return Err(AppError::NotFound(entry.original_path.clone()));
    };

    let restore_output = Command::new("gio")
        .args(["trash", "--restore", &trash_uri])
        .output()?;
    if !restore_output.status.success() || !original.exists() {
        let stderr = String::from_utf8_lossy(&restore_output.stderr)
            .trim()
            .to_string();
        return Err(AppError::ExternalCommandFailed(if stderr.is_empty() {
            "Failed to restore item from Trash".to_string()
        } else {
            stderr
        }));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn percent_encode_trash_path(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    let mut encoded = String::with_capacity(bytes.len());
    for &byte in bytes {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            let upper = (byte >> 4) & 0x0f;
            let lower = byte & 0x0f;
            encoded.push(hex_digit(upper));
            encoded.push(hex_digit(lower));
        }
    }
    encoded
}

#[cfg(target_os = "linux")]
fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

#[cfg(target_os = "linux")]
fn format_trash_utc_date(secs: u64, seconds_per_day: u64) -> String {
    let days_since_epoch = (secs / seconds_per_day) as i64;
    let time_of_day = secs % seconds_per_day;
    let hour = time_of_day / 3600;
    let minute = (time_of_day % 3600) / 60;
    let second = time_of_day % 60;

    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

#[cfg(target_os = "windows")]
fn move_to_trash_impl(path: &Path) -> Result<TrashedEntry, AppError> {
    use std::process::Command;

    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let escaped = resolved.to_string_lossy().replace('\'', "''");
    let script = if path.is_dir() {
        format!(
            "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory('{escaped}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
        )
    } else {
        format!(
            "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{escaped}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
        )
    };

    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::ExternalCommandFailed(if stderr.is_empty() {
            "Failed to move item to Recycle Bin".to_string()
        } else {
            stderr
        }));
    }
    Ok(TrashedEntry {
        original_path: resolved.to_string_lossy().into_owned(),
        trash_file_path: None,
        trash_info_path: None,
    })
}

#[cfg(target_os = "windows")]
fn restore_from_trash_impl(entry: &TrashedEntry, original: &Path) -> Result<(), AppError> {
    use std::process::Command;

    let parent = original
        .parent()
        .ok_or_else(|| AppError::InvalidOperation(entry.original_path.clone()))?;
    let name = original
        .file_name()
        .and_then(|part| part.to_str())
        .ok_or_else(|| AppError::InvalidName(entry.original_path.clone()))?;

    let escaped_parent = parent.to_string_lossy().replace('\'', "''");
    let escaped_name = name.replace('\'', "''");
    let script = format!(
        "$shell = New-Object -ComObject Shell.Application; \
         $bin = $shell.NameSpace(10); \
         $dest = $shell.NameSpace('{escaped_parent}'); \
         $target = $bin.Items() | Where-Object {{ $bin.GetDetailsOf($_, 1) -eq '{escaped_parent}' -and $bin.GetDetailsOf($_, 0) -eq '{escaped_name}' }} | Select-Object -Last 1; \
         if ($null -eq $target) {{ exit 2 }}; \
         $dest.MoveHere($target, 16)"
    );

    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()?;

    if !output.status.success() || !original.exists() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::ExternalCommandFailed(if stderr.is_empty() {
            "Failed to restore item from Recycle Bin".to_string()
        } else {
            stderr
        }));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn move_to_trash_impl(path: &Path) -> Result<TrashedEntry, AppError> {
    use std::process::Command;

    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let escaped = resolved
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let script = format!(
        "tell application \"Finder\"\nset deletedItem to delete POSIX file \"{escaped}\"\nPOSIX path of (deletedItem as alias)\nend tell"
    );

    let output = Command::new("osascript").args(["-e", &script]).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::ExternalCommandFailed(if stderr.is_empty() {
            "Failed to move item to Trash".to_string()
        } else {
            stderr
        }));
    }
    let trashed_path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(TrashedEntry {
        original_path: resolved.to_string_lossy().into_owned(),
        trash_file_path: if trashed_path.is_empty() {
            None
        } else {
            Some(trashed_path)
        },
        trash_info_path: None,
    })
}

#[cfg(target_os = "macos")]
fn restore_from_trash_impl(entry: &TrashedEntry, original: &Path) -> Result<(), AppError> {
    let trash_path = match &entry.trash_file_path {
        Some(path) => PathBuf::from(path),
        None => {
            let home = std::env::var_os("HOME").ok_or_else(|| {
                AppError::PathResolution("HOME environment variable is missing".to_string())
            })?;
            let file_name = original
                .file_name()
                .ok_or_else(|| AppError::InvalidName(entry.original_path.clone()))?;
            PathBuf::from(home).join(".Trash").join(file_name)
        }
    };

    if !trash_path.exists() {
        return Err(AppError::NotFound(trash_path.to_string_lossy().into_owned()));
    }
    move_path_back(&trash_path, original)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn create(label: &str) -> Result<Self, Box<dyn Error>> {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = std::env::temp_dir().join(format!("codify_trash_{label}_{nanos}"));
            fs::create_dir_all(&path)?;
            Ok(Self { path })
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn moves_to_trash_and_restores_file_and_folder() -> Result<(), Box<dyn Error>> {
        let sandbox = TempDirGuard::create("roundtrip")?;
        let work_dir = sandbox.path.join("work");
        let trash_dir = sandbox.path.join("trash");
        fs::create_dir_all(&work_dir)?;

        let file_path = work_dir.join("note.js");
        fs::write(&file_path, "const x = 1;")?;

        let trashed_file = move_to_trash_in_dir(&file_path, &trash_dir)?;
        assert!(!file_path.exists());
        let Some(trash_file) = trashed_file.trash_file_path.as_deref() else {
            return Err("missing trash file path".into());
        };
        let Some(trash_info) = trashed_file.trash_info_path.as_deref() else {
            return Err("missing trash info path".into());
        };
        assert!(Path::new(trash_file).exists());
        assert!(Path::new(trash_info).exists());

        let restored_path = restore_from_trash(&trashed_file)?;
        assert_eq!(restored_path, fs::canonicalize(&file_path)?);
        assert_eq!(fs::read_to_string(&file_path)?, "const x = 1;");
        assert!(!Path::new(trash_info).exists());

        let folder_path = work_dir.join("nested");
        fs::create_dir_all(&folder_path)?;
        fs::write(folder_path.join("inner.txt"), "hello")?;

        let trashed_folder = move_to_trash_in_dir(&folder_path, &trash_dir)?;
        assert!(!folder_path.exists());

        restore_from_trash(&trashed_folder)?;
        assert_eq!(
            fs::read_to_string(folder_path.join("inner.txt"))?,
            "hello"
        );
        Ok(())
    }
}
