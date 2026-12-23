use std::time::{Duration, Instant};

use crate::constants::updater::UPDATE_RESTART_DELAY_MS;
use crate::models::updater::{UpdatePhase, UpdateStatus};

#[derive(Debug, Default)]
pub struct UpdaterState {
    pub status: UpdateStatus,
    pub is_busy: bool,
    pub restart_at: Option<Instant>,
}

impl UpdaterState {
    pub fn begin_check(&mut self) {
        self.is_busy = true;
        self.restart_at = None;
        self.status = UpdateStatus {
            phase: UpdatePhase::Checking,
            ..UpdateStatus::default()
        };
    }

    pub fn set_status(&mut self, status: UpdateStatus) {
        self.status = status;
    }

    pub fn mark_up_to_date(&mut self) {
        self.is_busy = false;
        self.status = UpdateStatus {
            phase: UpdatePhase::UpToDate,
            ..UpdateStatus::default()
        };
    }

    pub fn mark_ready_to_restart(&mut self, version: String, now: Instant) {
        self.is_busy = false;
        self.status = UpdateStatus {
            phase: UpdatePhase::ReadyToRestart,
            version: Some(version),
            percent: 100,
            ..UpdateStatus::default()
        };
        self.restart_at = Some(now + Duration::from_millis(UPDATE_RESTART_DELAY_MS));
    }

    pub fn mark_failed(&mut self, message: String) {
        self.is_busy = false;
        self.status = UpdateStatus {
            phase: UpdatePhase::Failed,
            error: Some(message),
            ..UpdateStatus::default()
        };
    }

    pub fn should_restart(&self, now: Instant) -> bool {
        self.restart_at.is_some_and(|at| now >= at)
    }
}
