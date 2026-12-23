pub const APP_GITHUB_URL: &str = "https://github.com/kacpixcrf/codify";
pub const UPDATE_ENDPOINT_URL: &str =
    "https://github.com/kacpixcrf/codify/releases/latest/download/latest.json";
pub const UPDATE_PUBLIC_KEY: &str =
    "RWTW8rIfRNiOZOHaAjbR0oA9yyod5H35GTVEdfW9yg1xf19+/4w8LyBK";
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub const UPDATE_ARTIFACT_PREFIX: &str = "Codify-";
#[cfg(any(target_os = "linux", test))]
pub const UPDATE_APPIMAGE_SUFFIX: &str = ".AppImage";
#[cfg(target_os = "windows")]
pub const UPDATE_WINDOWS_INSTALLER_SUFFIX: &str = "-setup.exe";
#[cfg(target_os = "macos")]
pub const UPDATE_MACOS_STAGING_DIR: &str = "codify-update";
pub const UPDATE_CONNECT_TIMEOUT_SEC: u64 = 16;
pub const UPDATE_MAX_MANIFEST_BYTES: u64 = 65_536;
pub const UPDATE_MAX_ARTIFACT_BYTES: u64 = 268_435_456;
pub const UPDATE_CHUNK_SIZE: usize = 65_536;
pub const UPDATE_RESTART_DELAY_MS: u64 = 2_048;
pub const UPDATE_REPAINT_INTERVAL_MS: u64 = 64;
