use std::time::{SystemTime, UNIX_EPOCH};

/// Time source injected into request preparation for reproducible signatures.
pub trait Clock: Send + Sync {
    fn unix_seconds(&self) -> u64;

    fn unix_millis(&self) -> u64;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn unix_seconds(&self) -> u64 {
        duration_since_epoch().as_secs()
    }

    fn unix_millis(&self) -> u64 {
        u64::try_from(duration_since_epoch().as_millis()).unwrap_or(u64::MAX)
    }
}

fn duration_since_epoch() -> std::time::Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug)]
pub struct FixedClock {
    millis: u64,
}

impl FixedClock {
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self { millis }
    }
}

impl Clock for FixedClock {
    fn unix_seconds(&self) -> u64 {
        self.millis / 1_000
    }

    fn unix_millis(&self) -> u64 {
        self.millis
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, FixedClock};

    #[test]
    fn fixed_clock_is_consistent() {
        let clock = FixedClock::from_millis(1_700_000_000_999);
        assert_eq!(clock.unix_seconds(), 1_700_000_000);
        assert_eq!(clock.unix_millis(), 1_700_000_000_999);
    }
}
