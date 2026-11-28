//! `RemoteConfig`: how long remote waits may run, and how the client drives.

use std::time::Duration;

use icedwright_check::KeyboardLayout;

/// The environment variable that overrides [`RemoteConfig::timeout`], in milliseconds.
pub const TIMEOUT_ENV: &str = "ICEDWRIGHT_REMOTE_TIMEOUT";

/// A builder with typed fields. [`RemoteConfig::from_env`] reads only
/// `ICEDWRIGHT_REMOTE_TIMEOUT`.
#[must_use]
#[derive(Debug, Clone)]
pub struct RemoteConfig {
    pub(crate) timeout: Duration,
    pub(crate) launch_timeout: Duration,
    pub(crate) hang_after: Duration,
    pub(crate) exclusive_pointer: bool,
    pub(crate) os_keyboard: bool,
    pub(crate) layout: KeyboardLayout,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            launch_timeout: Duration::from_secs(30),
            hang_after: Duration::from_secs(120),
            exclusive_pointer: true,
            os_keyboard: false,
            layout: KeyboardLayout::default(),
        }
    }
}

impl RemoteConfig {
    /// The defaults, with `ICEDWRIGHT_REMOTE_TIMEOUT` applied when it holds whole
    /// milliseconds.
    pub fn from_env() -> Self {
        Self::default().with_env(std::env::var(TIMEOUT_ENV).ok().as_deref())
    }

    fn with_env(self, timeout: Option<&str>) -> Self {
        match timeout.and_then(|ms| ms.trim().parse::<u64>().ok()) {
            Some(ms) => self.timeout(Duration::from_millis(ms)),
            None => self,
        }
    }

    /// How long an action or `expect` waits for its condition. 30 seconds by default; a
    /// wait ends as soon as the condition holds.
    pub fn timeout(mut self, per_call: Duration) -> Self {
        self.timeout = per_call;
        self
    }

    /// How long `launch` waits for the endpoint to accept. 30 seconds by default.
    pub fn launch_timeout(mut self, until_accepting: Duration) -> Self {
        self.launch_timeout = until_accepting;
        self
    }

    /// How long a call with no condition of its own, such as `close`, waits with nothing
    /// progressing. 120 seconds by default.
    pub fn hang_after(mut self, no_progress: Duration) -> Self {
        self.hang_after = no_progress;
        self
    }

    /// Whether the real pointer is ignored while the client drives. On by default.
    pub fn exclusive_pointer(mut self, exclusive: bool) -> Self {
        self.exclusive_pointer = exclusive;
        self
    }

    /// Whether uncaptured keys go through the OS, which needs the app's `os-keyboard`
    /// feature.
    pub fn os_keyboard(mut self, enabled: bool) -> Self {
        self.os_keyboard = enabled;
        self
    }

    /// The keyboard layout text is typed through.
    pub fn keyboard_layout(mut self, layout: KeyboardLayout) -> Self {
        self.layout = layout;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_documented_ones() {
        let config = RemoteConfig::default();
        assert_eq!(config.timeout, Duration::from_secs(30));
        assert_eq!(config.launch_timeout, Duration::from_secs(30));
        assert_eq!(config.hang_after, Duration::from_secs(120));
        assert!(config.exclusive_pointer);
        assert!(!config.os_keyboard);
    }

    #[test]
    fn the_environment_overrides_only_the_timeout() {
        let config = RemoteConfig::default().with_env(Some("2500"));
        assert_eq!(config.timeout, Duration::from_millis(2500));
        assert_eq!(config.launch_timeout, Duration::from_secs(30));
        let ignored = RemoteConfig::default().with_env(Some("soon"));
        assert_eq!(ignored.timeout, Duration::from_secs(30));
    }
}
