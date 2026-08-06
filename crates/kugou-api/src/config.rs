use std::time::Duration;

/// Upstream application profile used for protocol defaults and signatures.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Platform {
    #[default]
    Standard,
    Lite,
}

impl Platform {
    #[must_use]
    pub const fn app_id(self) -> u32 {
        match self {
            Self::Standard => 1005,
            Self::Lite => 3116,
        }
    }

    #[must_use]
    pub const fn client_version(self) -> u32 {
        match self {
            Self::Standard => 20489,
            Self::Lite => 11440,
        }
    }
}

/// Per-client configuration. No setting is read from process-global state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientConfig {
    pub platform: Platform,
    pub timeout: Duration,
    pub proxy: Option<String>,
    pub user_agent: Option<String>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            platform: Platform::Standard,
            timeout: Duration::from_secs(30),
            proxy: None,
            user_agent: None,
        }
    }
}
