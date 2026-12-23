use std::fs;
use std::path::Path;

use crate::constants::filesystem::{
    BINARY_PROBE_BYTES, IGNORED_ENTRY_NAMES, MAX_FILE_SIZE_BYTES,
};
use crate::error::AppError;
use crate::models::filesystem::{DirectoryEntry, FileContent, WorkspaceRoot};

pub fn open_workspace_root(path: &str) -> Result<WorkspaceRoot, AppError> {
    let root_path = Path::new(path);
    if !root_path.exists() {
        return Err(AppError::NotFound(path.to_string()));
    }
    if !root_path.is_dir() {
        return Err(AppError::NotDirectory(path.to_string()));
    }

    let resolved = fs::canonicalize(root_path).unwrap_or_else(|_| root_path.to_path_buf());
    let resolved_str = resolved.to_string_lossy().into_owned();
    let name = resolved
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| resolved_str.clone());
    let entries = read_directory_entries(&resolved_str)?;

    Ok(WorkspaceRoot {
        name,
        path: resolved_str,
        entries,
    })
}

fn resolve_entry_is_dir(entry: &fs::DirEntry, entry_path: &Path) -> bool {
    entry
        .file_type()
        .map(|file_type| {
            if file_type.is_symlink() {
                entry_path.is_dir()
            } else {
                file_type.is_dir()
            }
        })
        .unwrap_or(false)
}

pub fn read_directory_entries(path: &str) -> Result<Vec<DirectoryEntry>, AppError> {
    let dir_path = Path::new(path);
    if !dir_path.exists() {
        return Err(AppError::NotFound(path.to_string()));
    }
    if !dir_path.is_dir() {
        return Err(AppError::NotDirectory(path.to_string()));
    }

    let mut entries = Vec::new();
    for entry_result in fs::read_dir(dir_path)? {
        let entry = entry_result?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if IGNORED_ENTRY_NAMES.contains(&name.as_str()) {
            continue;
        }

        let entry_path = entry.path();
        let is_dir = resolve_entry_is_dir(&entry, &entry_path);

        entries.push(DirectoryEntry {
            name,
            path: entry_path.to_string_lossy().into_owned(),
            is_dir,
        });
    }

    entries.sort_by(|left, right| {
        (!left.is_dir)
            .cmp(&(!right.is_dir))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });

    Ok(entries)
}

pub fn read_file_content(path: &str) -> Result<FileContent, AppError> {
    let file_path = Path::new(path);
    if !file_path.exists() {
        return Err(AppError::NotFound(path.to_string()));
    }
    if !file_path.is_file() {
        return Err(AppError::NotFile(path.to_string()));
    }

    let metadata = fs::metadata(file_path)?;
    if metadata.len() > MAX_FILE_SIZE_BYTES {
        return Err(AppError::FileTooLarge);
    }

    let bytes = fs::read(file_path)?;
    let contains_nul = bytes.iter().take(BINARY_PROBE_BYTES).any(|&byte| byte == 0);
    if contains_nul {
        return Ok(FileContent {
            path: path.to_string(),
            content: String::new(),
            is_binary: true,
        });
    }

    match String::from_utf8(bytes) {
        Ok(content) => Ok(FileContent {
            path: path.to_string(),
            content,
            is_binary: false,
        }),
        Err(_) => Ok(FileContent {
            path: path.to_string(),
            content: String::new(),
            is_binary: true,
        }),
    }
}

pub fn write_file_content(path: &str, content: &str) -> Result<(), AppError> {
    let file_path = Path::new(path);
    if file_path.exists() && !file_path.is_file() {
        return Err(AppError::NotFile(path.to_string()));
    }

    fs::write(file_path, content.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn create(label: &str) -> Result<Self, Box<dyn Error>> {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = std::env::temp_dir().join(format!(
                "codify_test_{}_{}_{}",
                label,
                std::process::id(),
                nanos
            ));
            fs::create_dir_all(&path)?;
            Ok(Self { path })
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn opens_workspace_filters_system_entries_and_sorts_folders_first() -> Result<(), Box<dyn Error>>
    {
        let guard = TempDirGuard::create("workspace")?;
        fs::create_dir_all(guard.path.join(".git"))?;
        fs::create_dir_all(guard.path.join("node_modules"))?;
        fs::create_dir_all(guard.path.join("src"))?;
        fs::write(guard.path.join(".DS_Store"), b"")?;
        fs::write(guard.path.join("Thumbs.db"), b"")?;
        fs::write(guard.path.join(".env"), b"PORT=3000")?;
        fs::write(guard.path.join("app.js"), b"console.log(1);")?;

        let path_str = guard.path.to_string_lossy().into_owned();
        let workspace = open_workspace_root(&path_str)?;

        let names: Vec<&str> = workspace
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, vec!["node_modules", "src", ".env", "app.js"]);
        assert!(workspace.entries[0].is_dir);
        assert!(workspace.entries[1].is_dir);
        assert!(!workspace.entries[2].is_dir);
        assert!(!workspace.entries[3].is_dir);
        Ok(())
    }

    #[test]
    fn reads_writes_and_detects_binary_files() -> Result<(), Box<dyn Error>> {
        let guard = TempDirGuard::create("files")?;
        let text_file = guard.path.join("index.js");
        let text_path = text_file.to_string_lossy().into_owned();

        write_file_content(&text_path, "const value = 42;\n")?;
        let loaded = read_file_content(&text_path)?;
        assert!(!loaded.is_binary);
        assert_eq!(loaded.content, "const value = 42;\n");

        let binary_file = guard.path.join("image.bin");
        fs::write(&binary_file, [0x89, 0x50, 0x4E, 0x47, 0x00, 0x01])?;
        let binary_path = binary_file.to_string_lossy().into_owned();
        let binary_loaded = read_file_content(&binary_path)?;
        assert!(binary_loaded.is_binary);
        assert!(binary_loaded.content.is_empty());
        Ok(())
    }
}
