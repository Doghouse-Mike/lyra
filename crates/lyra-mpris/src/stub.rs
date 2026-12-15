//! No-op MPRIS stub for non-Linux targets.

use lyra_core::{PlayerStatus, Track};

use crate::{Command, MprisError};

#[derive(Clone, Debug, Default)]
pub(crate) struct PlatformMpris;

impl PlatformMpris {
    pub(crate) fn start(
        _on_command: impl Fn(Command) + Send + Sync + 'static,
    ) -> Result<Self, MprisError> {
        Ok(Self)
    }

    pub(crate) fn update(
        &self,
        _track: Option<&Track>,
        _status: &PlayerStatus,
        _volume: f64,
        _can_next: bool,
        _can_prev: bool,
    ) {
    }
}
