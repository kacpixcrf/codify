use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::models::filesystem::{DirectoryEntry, TrashedEntry};
use crate::services::trash::{move_to_trash, restore_from_trash};

fn validate_entry_name(name: &str) -> Result<&str, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(AppError::InvalidName(name.to_string()));
    }
    Ok(trimmed)
}

pub(crate) fn to_directory_entry(path: &Path, is_dir: bool) -> DirectoryEntry {
    let name = path
        .file_name()
        .map(|part| part.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    DirectoryEntry {
        name,
        path: path.to_string_lossy().into_owned(),
        is_dir,
    }
}

fn ensure_parent_dir(parent_dir: &str) -> Result<PathBuf, AppError> {
    let parent = PathBuf::from(parent_dir);
    if !parent.exists() {
        return Err(AppError::NotFound(parent_dir.to_string()));
    }
    if !parent.is_dir() {
        return Err(AppError::NotDirectory(parent_dir.to_string()));
    }
    Ok(parent)
}

fn resolve_unique_copy_destination(source: &Path, target_dir: &Path) -> Result<PathBuf, AppError> {
    let file_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::InvalidName(source.to_string_lossy().into_owned()))?;

    let direct = target_dir.join(file_name);
    if !direct.exists() {
        return Ok(direct);
    }

    let (stem, ext) = if source.is_dir() {
        (file_name, "")
    } else {
        match file_name.rfind('.') {
            Some(dot) if dot > 0 => (&file_name[..dot], &file_name[dot..]),
            _ => (file_name, ""),
        }
    };

    let copy_candidate = target_dir.join(format!("{stem} copy{ext}"));
    if !copy_candidate.exists() {
        return Ok(copy_candidate);
    }

    let mut index: u32 = 2;
    loop {
        let numbered = target_dir.join(format!("{stem} copy {index}{ext}"));
        if !numbered.exists() {
            return Ok(numbered);
        }
        index = index.saturating_add(1);
    }
}

pub(crate) fn copy_recursive(source: &Path, destination: &Path) -> Result<(), AppError> {
    if source.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let child_source = entry.path();
            let child_dest = destination.join(entry.file_name());
            copy_recursive(&child_source, &child_dest)?;
        }
    } else {
        fs::copy(source, destination)?;
    }
    Ok(())
}

pub fn create_file(parent_dir: &str, name: &str) -> Result<DirectoryEntry, AppError> {
    let parent = ensure_parent_dir(parent_dir)?;
    let valid_name = validate_entry_name(name)?;
    let target = parent.join(valid_name);

    if target.exists() {
        return Err(AppError::AlreadyExists(target.to_string_lossy().into_owned()));
    }

    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)?;

    Ok(to_directory_entry(&target, false))
}

pub fn create_folder(parent_dir: &str, name: &str) -> Result<DirectoryEntry, AppError> {
    let parent = ensure_parent_dir(parent_dir)?;
    let valid_name = validate_entry_name(name)?;
    let target = parent.join(valid_name);

    if target.exists() {
        return Err(AppError::AlreadyExists(target.to_string_lossy().into_owned()));
    }

    fs::create_dir(&target)?;
    Ok(to_directory_entry(&target, true))
}

pub fn rename_entry(path: &str, new_name: &str) -> Result<DirectoryEntry, AppError> {
    let source = PathBuf::from(path);
    if !source.exists() {
        return Err(AppError::NotFound(path.to_string()));
    }

    let valid_name = validate_entry_name(new_name)?;
    let parent = source
        .parent()
        .ok_or_else(|| AppError::InvalidOperation(path.to_string()))?;
    let target = parent.join(valid_name);

    if target == source {
        return Ok(to_directory_entry(&source, source.is_dir()));
    }
    if target.exists() {
        return Err(AppError::AlreadyExists(target.to_string_lossy().into_owned()));
    }

    fs::rename(&source, &target)?;
    Ok(to_directory_entry(&target, target.is_dir()))
}

pub fn delete_entry(path: &str, permanent: bool) -> Result<Option<TrashedEntry>, AppError> {
    let target = PathBuf::from(path);
    if !target.exists() {
        return Err(AppError::NotFound(path.to_string()));
    }

    if !permanent {
        return Ok(Some(move_to_trash(&target)?));
    }

    if target.is_dir() {
        fs::remove_dir_all(&target)?;
    } else {
        fs::remove_file(&target)?;
    }
    Ok(None)
}

pub fn restore_trashed_entry(entry: &TrashedEntry) -> Result<DirectoryEntry, AppError> {
    let restored_path = restore_from_trash(entry)?;
    Ok(to_directory_entry(&restored_path, restored_path.is_dir()))
}

pub fn copy_entry(source_path: &str, target_dir: &str) -> Result<DirectoryEntry, AppError> {
    let source = PathBuf::from(source_path);
    if !source.exists() {
        return Err(AppError::NotFound(source_path.to_string()));
    }
    let target = ensure_parent_dir(target_dir)?;

    let canonical_source = fs::canonicalize(&source)?;
    let canonical_target = fs::canonicalize(&target)?;
    if source.is_dir() && canonical_target.starts_with(&canonical_source) {
        return Err(AppError::InvalidOperation(
            "Cannot copy a folder into itself or its subfolder".to_string(),
        ));
    }

    let destination = resolve_unique_copy_destination(&source, &target)?;
    copy_recursive(&source, &destination)?;
    Ok(to_directory_entry(&destination, destination.is_dir()))
}

pub fn move_entry(source_path: &str, target_dir: &str) -> Result<DirectoryEntry, AppError> {
    let source = PathBuf::from(source_path);
    if !source.exists() {
        return Err(AppError::NotFound(source_path.to_string()));
    }
    let target = ensure_parent_dir(target_dir)?;

    let canonical_source = fs::canonicalize(&source)?;
    let canonical_target = fs::canonicalize(&target)?;
    if source.is_dir() && canonical_target.starts_with(&canonical_source) {
        return Err(AppError::InvalidOperation(
            "Cannot move a folder into itself or its subfolder".to_string(),
        ));
    }

    let file_name = source
        .file_name()
        .ok_or_else(|| AppError::InvalidName(source_path.to_string()))?;
    let destination = target.join(file_name);

    if destination == source {
        return Ok(to_directory_entry(&source, source.is_dir()));
    }
    if destination.exists() {
        return Err(AppError::AlreadyExists(
            destination.to_string_lossy().into_owned(),
        ));
    }

    if fs::rename(&source, &destination).is_err() {
        copy_recursive(&source, &destination)?;
        if source.is_dir() {
            fs::remove_dir_all(&source)?;
        } else {
            fs::remove_file(&source)?;
        }
    }

    Ok(to_directory_entry(&destination, destination.is_dir()))
}

pub fn reveal_in_file_manager(path: &str) -> Result<(), AppError> {
    let target = PathBuf::from(path);
    if !target.exists() {
        return Err(AppError::NotFound(path.to_string()));
    }
    reveal_impl(&target)
}

pub fn open_external_url(url: &str) -> Result<(), AppError> {
    let trimmed = url.trim();
    let is_allowed_scheme = trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("mailto:");
    if !is_allowed_scheme {
        return Err(AppError::InvalidOperation(
            "Unsupported URL scheme".to_string(),
        ));
    }
    open::that_detached(trimmed).map_err(AppError::Io)
}

#[cfg(target_os = "linux")]
fn reveal_impl(target: &Path) -> Result<(), AppError> {
    use std::process::Command;

    let canonical = fs::canonicalize(target)?;
    let file_uri = format!("file://{}", canonical.to_string_lossy());
    let arg_array = format!("array:string:{file_uri}");

    let dbus_result = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.FileManager1",
            "--type=method_call",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
            &arg_array,
            "string:",
        ])
        .spawn();

    if dbus_result.is_ok() {
        return Ok(());
    }

    let fallback_dir = if canonical.is_dir() {
        canonical.as_path()
    } else {
        canonical.parent().unwrap_or(canonical.as_path())
    };
    open::that_detached(fallback_dir).map_err(AppError::Io)
}

#[cfg(target_os = "windows")]
fn reveal_impl(target: &Path) -> Result<(), AppError> {
    use std::process::Command;

    let select_arg = format!("/select,{}", target.to_string_lossy());
    Command::new("explorer").arg(select_arg).spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn reveal_impl(target: &Path) -> Result<(), AppError> {
    use std::process::Command;

    Command::new("open")
        .args(["-R", &target.to_string_lossy()])
        .spawn()?;
    Ok(())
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
            let path = std::env::temp_dir().join(format!("codify_ops_{label}_{nanos}"));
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
    fn creates_renames_and_deletes_entries() -> Result<(), Box<dyn Error>> {
        let guard = TempDirGuard::create("crud")?;
        let root_str = guard.path.to_string_lossy().into_owned();

        let created = create_file(&root_str, "alpha.js")?;
        assert!(!created.is_dir);
        assert!(Path::new(&created.path).is_file());

        let renamed = rename_entry(&created.path, "beta.ts")?;
        assert_eq!(renamed.name, "beta.ts");
        assert!(!Path::new(&created.path).exists());
        assert!(Path::new(&renamed.path).is_file());

        delete_entry(&renamed.path, true)?;
        assert!(!Path::new(&renamed.path).exists());
        Ok(())
    }

    #[test]
    fn copies_with_unique_names_and_prevents_cycle() -> Result<(), Box<dyn Error>> {
        let guard = TempDirGuard::create("copy")?;
        let root_str = guard.path.to_string_lossy().into_owned();

        let file = create_file(&root_str, "note.txt")?;
        let first_copy = copy_entry(&file.path, &root_str)?;
        assert_eq!(first_copy.name, "note copy.txt");
        let second_copy = copy_entry(&file.path, &root_str)?;
        assert_eq!(second_copy.name, "note copy 2.txt");

        let folder = create_folder(&root_str, "nested")?;
        let sub = create_folder(&folder.path, "inner")?;
        let cycle_err = move_entry(&folder.path, &sub.path);
        assert!(cycle_err.is_err());
        Ok(())
    }
}
