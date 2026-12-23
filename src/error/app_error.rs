use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("I/O operation failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Path does not exist: {0}")]
    NotFound(String),
    #[error("Path is not a directory: {0}")]
    NotDirectory(String),
    #[error("Path is not a file: {0}")]
    NotFile(String),
    #[error("File exceeds the maximum supported size")]
    FileTooLarge,
    #[error("Path already exists: {0}")]
    AlreadyExists(String),
    #[error("Invalid entry name: {0}")]
    InvalidName(String),
    #[error("Invalid file operation: {0}")]
    InvalidOperation(String),
    #[error("External command failed: {0}")]
    ExternalCommandFailed(String),
    #[error("Serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Application path resolution failed: {0}")]
    PathResolution(String),
    #[error("Clipboard operation failed: {0}")]
    Clipboard(String),
    #[error("Invalid regular expression: {0}")]
    InvalidRegex(String),
    #[error("Agent request failed: {0}")]
    Agent(String),
    #[error("Update failed: {0}")]
    Update(String),
}
