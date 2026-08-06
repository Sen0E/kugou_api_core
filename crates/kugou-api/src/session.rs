use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

/// Serializable state owned by one client/account.
///
/// The custom `Debug` implementation intentionally redacts authentication and
/// device identifiers. Persistence and encryption are responsibilities of the
/// host application.
#[derive(Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub token: Option<String>,
    pub user_id: Option<u64>,
    pub dfid: Option<String>,
    pub mid: String,
    pub guid: String,
    pub dev: String,
    pub mac: String,
    pub webgl: Option<String>,
    pub extra_cookies: BTreeMap<String, String>,
}

impl fmt::Debug for Session {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Session")
            .field("token", &self.token.as_ref().map(|_| "[REDACTED]"))
            .field("user_id", &self.user_id)
            .field("dfid", &self.dfid.as_ref().map(|_| "[REDACTED]"))
            .field("mid", &"[REDACTED]")
            .field("guid", &"[REDACTED]")
            .field("dev", &"[REDACTED]")
            .field("mac", &"[REDACTED]")
            .field("webgl", &self.webgl.as_ref().map(|_| "[REDACTED]"))
            .field("extra_cookies", &"[REDACTED]")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::Session;

    #[test]
    fn debug_redacts_secrets() {
        let session = Session {
            token: Some("secret-token".into()),
            mid: "secret-mid".into(),
            ..Session::default()
        };
        let debug = format!("{session:?}");
        assert!(!debug.contains("secret-token"));
        assert!(!debug.contains("secret-mid"));
        assert!(debug.contains("[REDACTED]"));
    }
}
