pub const IGNORED_ENTRY_NAMES: &[&str] = &[".git", ".DS_Store", "Thumbs.db"];

pub const WATCHER_IGNORED_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".next",
    "dist",
    "build",
    "__pycache__",
];

pub const MAX_FILE_SIZE_BYTES: u64 = 16 * 1024 * 1024;
pub const BINARY_PROBE_BYTES: usize = 8192;
pub const WATCHER_DEBOUNCE_MS: u64 = 256;
pub const SEARCH_MAX_FILE_BYTES: u64 = 1_048_576;
pub const SEARCH_MAX_FILES: usize = 4096;
pub const SEARCH_MAX_RESULTS: usize = 512;
pub const SEARCH_DEBOUNCE_MS: u64 = 128;
pub const SELF_WRITE_IGNORE_MS: u64 = 2048;
