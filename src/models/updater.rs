use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub platforms: HashMap<String, PlatformArtifact>,
}

#[derive(Debug, Deserialize)]
pub struct PlatformArtifact {
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Downloading,
    Installing,
    ReadyToRestart,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateStatus {
    pub phase: UpdatePhase,
    pub version: Option<String>,
    pub bytes_downloaded: u64,
    pub bytes_total: u64,
    pub percent: u8,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    Status(UpdateStatus),
    UpToDate { silent: bool },
    ReadyToRestart { version: String },
    Failed { message: String, silent: bool },
}
