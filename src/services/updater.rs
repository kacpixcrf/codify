use std::io::Read;
#[cfg(any(target_os = "linux", target_os = "macos", test))]
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use ureq::Agent;

use crate::constants::updater::{
    UPDATE_CHUNK_SIZE, UPDATE_CONNECT_TIMEOUT_SEC, UPDATE_ENDPOINT_URL, UPDATE_MAX_ARTIFACT_BYTES,
    UPDATE_MAX_MANIFEST_BYTES, UPDATE_PUBLIC_KEY,
};
#[cfg(any(target_os = "linux", test))]
use crate::constants::updater::{UPDATE_APPIMAGE_SUFFIX, UPDATE_ARTIFACT_PREFIX};
use crate::error::AppError;
use crate::i18n::en::{
    APP_VERSION, UPDATE_ERROR_ARTIFACT_TOO_LARGE, UPDATE_ERROR_SIGNATURE_INVALID,
    UPDATE_ERROR_UNSUPPORTED_PLATFORM,
};
use crate::models::updater::{UpdateEvent, UpdateManifest, UpdatePhase, UpdateStatus};

pub fn platform_key() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("darwin-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("darwin-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else {
        None
    }
}

pub fn parse_newer_version(current: &str, candidate: &str) -> Option<Version> {
    let current_version = Version::parse(current.trim_start_matches('v')).ok()?;
    let candidate_version = Version::parse(candidate.trim_start_matches('v')).ok()?;
    (candidate_version > current_version).then_some(candidate_version)
}

#[cfg(any(target_os = "linux", test))]
fn is_versioned_appimage_name(file_name: &str) -> bool {
    file_name.starts_with(UPDATE_ARTIFACT_PREFIX) && file_name.ends_with(UPDATE_APPIMAGE_SUFFIX)
}

#[cfg(any(target_os = "linux", test))]
fn target_appimage_path(current_path: &Path, new_version: &Version) -> PathBuf {
    let file_name = current_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if is_versioned_appimage_name(file_name) {
        let next_name = format!("{UPDATE_ARTIFACT_PREFIX}{new_version}{UPDATE_APPIMAGE_SUFFIX}");
        if let Some(parent) = current_path.parent() {
            return parent.join(next_name);
        }
        return PathBuf::from(next_name);
    }
    current_path.to_path_buf()
}

fn build_updater_agent() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(UPDATE_CONNECT_TIMEOUT_SEC)))
        .build()
        .into()
}

fn verify_signature(bytes: &[u8], signature_text: &str) -> Result<(), AppError> {
    let public_key = PublicKey::from_base64(UPDATE_PUBLIC_KEY)
        .map_err(|_| AppError::Update(UPDATE_ERROR_SIGNATURE_INVALID.to_owned()))?;
    let signature = Signature::decode(signature_text)
        .map_err(|_| AppError::Update(UPDATE_ERROR_SIGNATURE_INVALID.to_owned()))?;
    public_key
        .verify(bytes, &signature, false)
        .map_err(|_| AppError::Update(UPDATE_ERROR_SIGNATURE_INVALID.to_owned()))
}

fn fetch_manifest(agent: &Agent) -> Result<UpdateManifest, AppError> {
    let mut response = agent
        .get(UPDATE_ENDPOINT_URL)
        .call()
        .map_err(|err| AppError::Update(err.to_string()))?;
    let body = response
        .body_mut()
        .with_config()
        .limit(UPDATE_MAX_MANIFEST_BYTES)
        .read_to_string()
        .map_err(|err| AppError::Update(err.to_string()))?;
    serde_json::from_str::<UpdateManifest>(&body).map_err(AppError::Serialization)
}

fn download_artifact(
    agent: &Agent,
    url: &str,
    version: &str,
    on_event: &impl Fn(UpdateEvent),
) -> Result<Vec<u8>, AppError> {
    let mut response = agent
        .get(url)
        .call()
        .map_err(|err| AppError::Update(err.to_string()))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(0);
    if total > UPDATE_MAX_ARTIFACT_BYTES {
        return Err(AppError::Update(
            UPDATE_ERROR_ARTIFACT_TOO_LARGE.to_owned(),
        ));
    }

    let capacity = usize::try_from(total.min(UPDATE_MAX_ARTIFACT_BYTES)).unwrap_or(0);
    let mut buffer = Vec::with_capacity(capacity);
    let mut reader = response.body_mut().as_reader();
    let mut chunk = [0u8; UPDATE_CHUNK_SIZE];
    let mut downloaded = 0u64;

    loop {
        let read_count = reader
            .read(&mut chunk)
            .map_err(|err| AppError::Update(err.to_string()))?;
        if read_count == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(read_count as u64);
        if downloaded > UPDATE_MAX_ARTIFACT_BYTES {
            return Err(AppError::Update(
                UPDATE_ERROR_ARTIFACT_TOO_LARGE.to_owned(),
            ));
        }
        buffer.extend_from_slice(&chunk[..read_count]);
        let percent = downloaded
            .saturating_mul(100)
            .checked_div(total)
            .unwrap_or(0)
            .min(100) as u8;
        on_event(UpdateEvent::Status(UpdateStatus {
            phase: UpdatePhase::Downloading,
            version: Some(version.to_owned()),
            bytes_downloaded: downloaded,
            bytes_total: total,
            percent,
            error: None,
        }));
    }

    Ok(buffer)
}

pub fn check_and_install(silent: bool, on_event: impl Fn(UpdateEvent)) {
    let result = run_check_and_install(&on_event);
    match result {
        Ok(Some(version)) => on_event(UpdateEvent::ReadyToRestart { version }),
        Ok(None) => on_event(UpdateEvent::UpToDate { silent }),
        Err(err) => on_event(UpdateEvent::Failed {
            message: err.to_string(),
            silent,
        }),
    }
}

fn run_check_and_install(on_event: &impl Fn(UpdateEvent)) -> Result<Option<String>, AppError> {
    let Some(platform) = platform_key() else {
        return Err(AppError::Update(
            UPDATE_ERROR_UNSUPPORTED_PLATFORM.to_owned(),
        ));
    };
    on_event(UpdateEvent::Status(UpdateStatus {
        phase: UpdatePhase::Checking,
        ..UpdateStatus::default()
    }));

    let agent = build_updater_agent();
    let manifest = fetch_manifest(&agent)?;
    let Some(new_version) = parse_newer_version(APP_VERSION, &manifest.version) else {
        return Ok(None);
    };
    let Some(artifact) = manifest.platforms.get(platform) else {
        return Ok(None);
    };

    let version_text = new_version.to_string();
    let bytes = download_artifact(&agent, &artifact.url, &version_text, on_event)?;
    verify_signature(&bytes, &artifact.signature)?;

    on_event(UpdateEvent::Status(UpdateStatus {
        phase: UpdatePhase::Installing,
        version: Some(version_text.clone()),
        bytes_downloaded: bytes.len() as u64,
        bytes_total: bytes.len() as u64,
        percent: 100,
        error: None,
    }));

    apply_update(&bytes, &new_version)?;
    Ok(Some(version_text))
}

#[cfg(target_os = "linux")]
fn strip_appdir_entries(command: &mut std::process::Command, var_name: &str, appdir: &str) {
    let Ok(value) = std::env::var(var_name) else {
        return;
    };
    let filtered: Vec<&str> = value
        .split(':')
        .filter(|entry| !entry.is_empty() && !entry.starts_with(appdir))
        .collect();
    if filtered.is_empty() {
        command.env_remove(var_name);
    } else {
        command.env(var_name, filtered.join(":"));
    }
}

#[cfg(target_os = "linux")]
fn clear_appimage_env(command: &mut std::process::Command) {
    let Ok(appdir) = std::env::var("APPDIR") else {
        return;
    };
    if appdir.is_empty() {
        return;
    }
    strip_appdir_entries(command, "LD_LIBRARY_PATH", &appdir);
    strip_appdir_entries(command, "LD_PRELOAD", &appdir);
}

#[cfg(target_os = "linux")]
fn apply_update(bytes: &[u8], new_version: &Version) -> Result<(), AppError> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    use crate::i18n::en::UPDATE_ERROR_APPIMAGE_MISSING;

    let current_path = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| AppError::Update(UPDATE_ERROR_APPIMAGE_MISSING.to_owned()))?;
    let target_path = target_appimage_path(&current_path, new_version);
    let staging_path = target_path.with_extension("AppImage.tmp");
    fs::write(&staging_path, bytes)?;
    let mut permissions = fs::metadata(&staging_path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&staging_path, permissions)?;
    fs::rename(&staging_path, &target_path)?;
    if target_path != current_path {
        let _ = fs::remove_file(&current_path);
    }
    let mut command = Command::new(&target_path);
    clear_appimage_env(&mut command);
    command.spawn()?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn apply_update(bytes: &[u8], new_version: &Version) -> Result<(), AppError> {
    use std::fs;
    use std::process::Command;

    use crate::constants::updater::{UPDATE_ARTIFACT_PREFIX, UPDATE_WINDOWS_INSTALLER_SUFFIX};

    let installer_name =
        format!("{UPDATE_ARTIFACT_PREFIX}{new_version}{UPDATE_WINDOWS_INSTALLER_SUFFIX}");
    let installer_path = std::env::temp_dir().join(installer_name);
    fs::write(&installer_path, bytes)?;
    Command::new(&installer_path).spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn apply_update(bytes: &[u8], _new_version: &Version) -> Result<(), AppError> {
    use std::fs;
    use std::io::Cursor;
    use std::process::Command;

    use flate2::read::GzDecoder;
    use tar::Archive;

    use crate::constants::updater::UPDATE_MACOS_STAGING_DIR;
    use crate::i18n::en::{UPDATE_ERROR_ARCHIVE_BUNDLE_MISSING, UPDATE_ERROR_BUNDLE_MISSING};

    let executable = std::env::current_exe()?;
    let app_bundle = executable
        .ancestors()
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("app"))
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::Update(UPDATE_ERROR_BUNDLE_MISSING.to_owned()))?;
    let parent_dir = app_bundle
        .parent()
        .ok_or_else(|| AppError::Update(UPDATE_ERROR_BUNDLE_MISSING.to_owned()))?;
    let staging_dir = std::env::temp_dir().join(UPDATE_MACOS_STAGING_DIR);
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    fs::create_dir_all(&staging_dir)?;
    let decoder = GzDecoder::new(Cursor::new(bytes));
    let mut archive = Archive::new(decoder);
    archive
        .unpack(&staging_dir)
        .map_err(|err| AppError::Update(err.to_string()))?;
    let extracted_bundle = fs::read_dir(&staging_dir)?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().and_then(|ext| ext.to_str()) == Some("app"))
        .ok_or_else(|| AppError::Update(UPDATE_ERROR_ARCHIVE_BUNDLE_MISSING.to_owned()))?;
    let bundle_name = app_bundle
        .file_name()
        .ok_or_else(|| AppError::Update(UPDATE_ERROR_BUNDLE_MISSING.to_owned()))?;
    let destination = parent_dir.join(bundle_name);
    let backup = destination.with_extension("app.old");
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    fs::rename(&destination, &backup)?;
    if let Err(err) = fs::rename(&extracted_bundle, &destination) {
        let _ = fs::rename(&backup, &destination);
        return Err(AppError::Update(err.to_string()));
    }
    let _ = fs::remove_dir_all(&backup);
    let _ = fs::remove_dir_all(&staging_dir);
    Command::new("open").arg(&destination).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_update_public_key() {
        assert!(PublicKey::from_base64(UPDATE_PUBLIC_KEY).is_ok());
    }

    #[test]
    fn compares_semantic_versions() {
        assert!(parse_newer_version("0.1.0", "0.2.0").is_some());
        assert!(parse_newer_version("0.1.0", "v0.1.1").is_some());
        assert!(parse_newer_version("0.1.0", "0.1.0").is_none());
        assert!(parse_newer_version("0.2.0", "0.1.9").is_none());
    }

    #[test]
    fn resolves_appimage_target_path() {
        let Ok(next) = Version::parse("0.2.0") else {
            panic!("valid semver");
        };
        assert_eq!(
            target_appimage_path(
                Path::new("/home/user/Applications/Codify-0.1.0.AppImage"),
                &next
            ),
            PathBuf::from("/home/user/Applications/Codify-0.2.0.AppImage")
        );
        assert_eq!(
            target_appimage_path(
                Path::new("/home/user/Applications/CustomCodify.AppImage"),
                &next
            ),
            PathBuf::from("/home/user/Applications/CustomCodify.AppImage")
        );
    }
}
