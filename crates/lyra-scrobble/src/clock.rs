//! Time source for play-counting and retry backoff. Tests inject [`ManualClock`].

use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[cfg(test)]
use std::sync::Mutex;
#[cfg(test)]
use std::time::Duration;

pub(crate) trait Clock: Send + Sync {
    fn instant(&self) -> Instant;
    fn unix_secs(&self) -> u64;
}

pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn instant(&self) -> Instant {
        Instant::now()
    }

    fn unix_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Shared clock tests advance between `tick` calls. Wall time and the unix timestamp move together.
#[cfg(test)]
pub(crate) struct ManualClock {
    origin: Instant,
    offset_ms: Mutex<u64>,
    unix_base: u64,
}

#[cfg(test)]
impl ManualClock {
    pub(crate) fn new(unix_base: u64) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            origin: Instant::now(),
            offset_ms: Mutex::new(0),
            unix_base,
        })
    }

    pub(crate) fn advance(&self, by: Duration) {
        let mut offset = self.offset_ms.lock().unwrap_or_else(|e| e.into_inner());
        *offset = offset.saturating_add(duration_ms(by));
    }
}

#[cfg(test)]
impl Clock for ManualClock {
    fn instant(&self) -> Instant {
        let offset = *self.offset_ms.lock().unwrap_or_else(|e| e.into_inner());
        self.origin + Duration::from_millis(offset)
    }

    fn unix_secs(&self) -> u64 {
        let offset = *self.offset_ms.lock().unwrap_or_else(|e| e.into_inner());
        self.unix_base.saturating_add(offset / 1000)
    }
}

#[cfg(test)]
fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
