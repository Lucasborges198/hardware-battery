/// First-run defaults are applied only when no configuration file existed.
pub fn autostart_enabled(config_exists: bool, configured: bool) -> bool {
    if config_exists {
        configured
    } else {
        true
    }
}

/// Keeps the resident app running if the Windows Run entry cannot be written.
pub fn autostart_after_attempt(requested: bool, succeeded: bool) -> bool {
    requested && succeeded
}

/// Whether an enabled Run entry should be refreshed for a moved executable.
pub fn autostart_path_needs_repair(enabled: bool, registered: Option<&str>, current: &str) -> bool {
    enabled && registered != Some(current)
}

/// Coalesces bursts of PnP notifications into one refresh after a quiet period.
#[derive(Debug)]
pub struct DeviceChangeDebouncer {
    delay_ms: u64,
    due_at: Option<u64>,
}

impl DeviceChangeDebouncer {
    pub fn new(delay_ms: u64) -> Self {
        Self {
            delay_ms,
            due_at: None,
        }
    }

    pub fn notify(&mut self, now_ms: u64) {
        self.due_at = Some(now_ms.saturating_add(self.delay_ms));
    }

    pub fn take_due(&mut self, now_ms: u64) -> bool {
        if self.due_at.is_some_and(|deadline| now_ms >= deadline) {
            self.due_at = None;
            true
        } else {
            false
        }
    }
}
