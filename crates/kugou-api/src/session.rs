use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use crate::{
    Error,
    protocol::{
        crypto::md5_hex,
        device::{RandomSource, random_alphanumeric, random_uuid_v4},
        mid,
    },
};

/// Serializable state owned by one client/account.
///
/// The custom `Debug` implementation intentionally redacts authentication and
/// device identifiers. Persistence and encryption are responsibilities of the
/// host application.
#[derive(Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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

impl Session {
    /// Generate anonymous device state for a new client.
    ///
    /// # Errors
    ///
    /// Propagates entropy-source failures.
    pub fn generate(random: &dyn RandomSource) -> Result<Self, Error> {
        let uuid = random_uuid_v4(random)?;
        let guid = md5_hex(uuid.as_bytes());
        let mut webgl_bytes = [0_u8; 8];
        random.fill_bytes(&mut webgl_bytes)?;
        Ok(Self {
            mid: mid::calculate(&guid),
            guid,
            dev: random_alphanumeric(random, 10)?,
            mac: "02:00:00:00:00:00".into(),
            webgl: Some(u64::from_be_bytes(webgl_bytes).to_string()),
            ..Self::default()
        })
    }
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
