use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::constants::session::{
    SESSION_APPLICATION, SESSION_ORGANIZATION, SESSION_QUALIFIER, SETTINGS_FILE_NAME,
};
use crate::error::AppError;
use crate::models::settings::AppSettings;

pub fn resolve_config_dir_path() -> Result<PathBuf, AppError> {
    let project_dirs =
        ProjectDirs::from(SESSION_QUALIFIER, SESSION_ORGANIZATION, SESSION_APPLICATION)
            .ok_or_else(|| {
                AppError::PathResolution("Could not determine configuration directory".to_string())
            })?;
    Ok(project_dirs.config_dir().to_path_buf())
}

pub fn resolve_settings_file_path() -> Result<PathBuf, AppError> {
    Ok(resolve_config_dir_path()?.join(SETTINGS_FILE_NAME))
}

pub fn load_app_settings() -> Result<AppSettings, AppError> {
    let path = resolve_settings_file_path()?;
    load_app_settings_from_path(&path)
}

pub fn save_app_settings(settings: &AppSettings) -> Result<(), AppError> {
    let path = resolve_settings_file_path()?;
    save_app_settings_to_path(&path, settings)
}

pub fn load_app_settings_from_path(path: &Path) -> Result<AppSettings, AppError> {
    if !path.is_file() {
        return Ok(AppSettings::default());
    }
    let raw = fs::read_to_string(path)?;
    let parsed: AppSettings = serde_json::from_str(&raw)?;
    Ok(parsed.sanitized())
}

pub fn save_app_settings_to_path(path: &Path, settings: &AppSettings) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let serialized = serde_json::to_string_pretty(settings)?;
    fs::write(path, serialized.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::settings::ThemeMode;
    use std::error::Error;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn create(label: &str) -> Result<Self, Box<dyn Error>> {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = std::env::temp_dir().join(format!("codify_settings_{label}_{nanos}"));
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
    fn saves_loads_and_sanitizes_settings() -> Result<(), Box<dyn Error>> {
        let guard = TempDirGuard::create("roundtrip")?;
        let path = guard.path.join("config").join(SETTINGS_FILE_NAME);
        let original = AppSettings {
            editor_font_size: 16.0,
            line_height_factor: 1.8,
            tab_size: 4,
            auto_close_pairs: false,
            show_line_numbers: false,
            show_toasts: false,
            word_wrap: true,
            theme: ThemeMode::Light,
            ui_font_size: 14.0,
        };
        save_app_settings_to_path(&path, &original)?;
        let loaded = load_app_settings_from_path(&path)?;
        assert_eq!(loaded, original);

        let invalid = AppSettings {
            editor_font_size: 999.0,
            line_height_factor: 0.1,
            tab_size: 3,
            auto_close_pairs: true,
            show_line_numbers: true,
            show_toasts: true,
            word_wrap: false,
            theme: ThemeMode::Dark,
            ui_font_size: 2.0,
        };
        save_app_settings_to_path(&path, &invalid)?;
        let clamped = load_app_settings_from_path(&path)?;
        assert_eq!(clamped.tab_size, 2);
        assert!(clamped.editor_font_size <= 32.0);
        assert!(clamped.line_height_factor >= 1.0);
        assert!(clamped.ui_font_size >= 10.0);
        Ok(())
    }
}
