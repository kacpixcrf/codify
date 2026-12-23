#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupState {
    settings_loaded: bool,
    agent_config_loaded: bool,
    workspace_loaded: bool,
    update_check_pending: bool,
    check_updates_on_startup: bool,
}

impl Default for StartupState {
    fn default() -> Self {
        Self::new(false)
    }
}

impl StartupState {
    pub fn new(check_updates_on_startup: bool) -> Self {
        Self {
            settings_loaded: false,
            agent_config_loaded: false,
            workspace_loaded: false,
            update_check_pending: check_updates_on_startup,
            check_updates_on_startup,
        }
    }

    pub fn mark_settings_loaded(&mut self) {
        self.settings_loaded = true;
    }

    pub fn mark_agent_config_loaded(&mut self) {
        self.agent_config_loaded = true;
    }

    pub fn mark_workspace_loaded(&mut self) {
        self.workspace_loaded = true;
    }

    pub fn mark_update_check_done(&mut self) {
        self.update_check_pending = false;
    }

    pub fn is_update_check_pending(&self) -> bool {
        self.update_check_pending
    }

    pub fn is_loading(&self) -> bool {
        !self.settings_loaded
            || !self.agent_config_loaded
            || !self.workspace_loaded
            || self.update_check_pending
    }

    pub fn progress_ratio(&self) -> f32 {
        let total = if self.check_updates_on_startup {
            4.0
        } else {
            3.0
        };
        let completed = u8::from(self.settings_loaded)
            + u8::from(self.agent_config_loaded)
            + u8::from(self.workspace_loaded)
            + u8::from(self.check_updates_on_startup && !self.update_check_pending);
        (completed as f32 / total).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_local_startup_completion_without_update_check() {
        let mut startup = StartupState::new(false);
        assert!(startup.is_loading());
        assert_eq!(startup.progress_ratio(), 0.0);

        startup.mark_settings_loaded();
        assert!(startup.is_loading());
        assert!((startup.progress_ratio() - (1.0 / 3.0)).abs() < 0.001);

        startup.mark_agent_config_loaded();
        assert!(startup.is_loading());
        assert!((startup.progress_ratio() - (2.0 / 3.0)).abs() < 0.001);

        startup.mark_workspace_loaded();
        assert!(!startup.is_loading());
        assert_eq!(startup.progress_ratio(), 1.0);
    }

    #[test]
    fn waits_for_update_check_when_enabled() {
        let mut startup = StartupState::new(true);
        startup.mark_settings_loaded();
        startup.mark_agent_config_loaded();
        startup.mark_workspace_loaded();
        assert!(startup.is_loading());
        assert!(startup.is_update_check_pending());
        assert_eq!(startup.progress_ratio(), 0.75);

        startup.mark_update_check_done();
        assert!(!startup.is_loading());
        assert!(!startup.is_update_check_pending());
        assert_eq!(startup.progress_ratio(), 1.0);
    }
}
