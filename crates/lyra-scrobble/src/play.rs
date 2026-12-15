//! When a play counts, driven entirely by [`observe`] from status ticks.
//!
//! Last.fm: the track must be longer than 30 seconds, and it must have been played for at least
//! half its duration or 4 minutes, whichever comes first. Played time is the audio actually
//! heard: pauses add nothing, a forward seek does not count the skip, and replaying a stretch
//! already heard does not count it again. Repeat-one (position returns to the start after the
//! track reached its end, or after `Ended`) starts a new play that can count again.

use std::time::Instant;

use lyra_core::{PlayerState, PlayerStatus, Track};

use crate::queue::QueuedScrobble;

/// Position/wall mismatch above this is a seek, not playback. Status is polled at 4 Hz.
const SEEK_SLOP_MS: u64 = 2_000;
/// A restart is a jump back to within this of the start.
const RESTART_AT_MS: u64 = 1_500;
/// Previous position within this of the duration counts as "reached the end".
const RESTART_END_SLACK_MS: u64 = 3_000;
const FOUR_MINUTES_MS: u64 = 4 * 60 * 1_000;
const MIN_DURATION_MS: u64 = 30_000;

pub(crate) fn duration_to_ms(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// `None` when the track is too short to ever scrobble.
pub(crate) fn threshold_ms(duration_ms: u64) -> Option<u64> {
    if duration_ms <= MIN_DURATION_MS {
        return None;
    }
    Some(duration_ms.div_ceil(2).min(FOUR_MINUTES_MS))
}

pub(crate) fn played_enough(duration_ms: u64, played_ms: u64) -> bool {
    threshold_ms(duration_ms).is_some_and(|need| played_ms >= need)
}

pub(crate) fn track_key(track: &Track) -> String {
    if !track.id.is_empty() {
        track.id.clone()
    } else {
        format!("{}\u{1}{}\u{1}{}", track.artist, track.title, track.album)
    }
}

/// Zero-allocation equivalent of `track_key(track) == key`.
pub(crate) fn track_matches_key(track: &Track, key: &str) -> bool {
    if !track.id.is_empty() {
        return key == track.id;
    }
    let Some(rest) = key.strip_prefix(track.artist.as_str()) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\u{1}') else {
        return false;
    };
    let Some(rest) = rest.strip_prefix(track.title.as_str()) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('\u{1}') else {
        return false;
    };
    rest == track.album
}

pub(crate) struct PlaySession {
    track_key: String,
    artist: String,
    title: String,
    album: String,
    track_number: Option<u32>,
    duration_ms: u64,
    started_at: Option<u64>,
    coverage: Vec<(u64, u64)>,
    queued: bool,
    last_position_ms: Option<u64>,
    last_instant: Option<Instant>,
    last_playing: bool,
    last_state: PlayerState,
}

impl PlaySession {
    fn start(track: &Track, key: &str) -> Self {
        Self {
            track_key: key.to_string(),
            artist: track.artist.trim().to_string(),
            title: track.title.trim().to_string(),
            album: track.album.trim().to_string(),
            track_number: track.track_number,
            duration_ms: track.duration_ms,
            started_at: None,
            coverage: Vec::new(),
            queued: false,
            last_position_ms: None,
            last_instant: None,
            last_playing: false,
            last_state: PlayerState::Idle,
        }
    }

    fn sample(
        &mut self,
        status: &PlayerStatus,
        now: Instant,
        unix_secs: u64,
    ) -> Option<QueuedScrobble> {
        self.note(status, now, unix_secs);
        self.emit_if_due()
    }

    fn note(&mut self, status: &PlayerStatus, now: Instant, unix_secs: u64) {
        let pos = duration_to_ms(status.position);
        let playing = status.state == PlayerState::Playing;
        if let (Some(prev_pos), Some(prev_at), true) =
            (self.last_position_ms, self.last_instant, self.last_playing)
        {
            note_progress(&mut self.coverage, prev_pos, prev_at, pos, now);
        }
        if self.duration_ms == 0 {
            let from_status = duration_to_ms(status.duration);
            if from_status > 0 {
                self.duration_ms = from_status;
            }
        }
        if playing && self.started_at.is_none() && unix_secs > 0 {
            self.started_at = Some(unix_secs);
        }
        self.last_position_ms = Some(pos);
        self.last_instant = Some(now);
        self.last_playing = playing;
        self.last_state = status.state;
    }

    fn emit_if_due(&mut self) -> Option<QueuedScrobble> {
        if self.queued || !played_enough(self.duration_ms, covered_ms(&self.coverage)) {
            return None;
        }
        let item = self.to_queued()?;
        self.queued = true;
        Some(item)
    }

    fn to_queued(&self) -> Option<QueuedScrobble> {
        let timestamp = self.started_at?;
        if self.artist.is_empty() || self.title.is_empty() {
            return None;
        }
        let duration_secs = u32::try_from(self.duration_ms / 1_000).unwrap_or(u32::MAX);
        Some(QueuedScrobble::new(
            self.artist.clone(),
            self.title.clone(),
            self.album.clone(),
            timestamp,
            duration_secs,
            self.track_number,
        ))
    }
}

/// Feed one status tick. Returns scrobbles that just became due (zero or one, rarely two if a
/// repeat lands on the same tick as the previous play crossing the threshold).
pub(crate) fn observe(
    current: &mut Option<PlaySession>,
    track: Option<&Track>,
    status: &PlayerStatus,
    now: Instant,
    unix_secs: u64,
) -> Vec<QueuedScrobble> {
    let Some(track) = track else {
        return finish(current);
    };
    if track.artist.trim().is_empty() || track.title.trim().is_empty() {
        return finish(current);
    }

    let same_track = current
        .as_ref()
        .is_some_and(|session| track_matches_key(track, &session.track_key));
    let restart = same_track
        && current
            .as_ref()
            .is_some_and(|session| is_restart(session, status));
    let changed = current.is_some() && !same_track;

    let mut out = Vec::new();
    if current.is_none() || changed || restart {
        out.extend(finish(current));
        let key = track_key(track);
        *current = Some(PlaySession::start(track, &key));
    }
    if let Some(session) = current.as_mut()
        && let Some(item) = session.sample(status, now, unix_secs)
    {
        out.push(item);
    }
    out
}

fn finish(current: &mut Option<PlaySession>) -> Vec<QueuedScrobble> {
    current
        .take()
        .and_then(|mut session| session.emit_if_due())
        .into_iter()
        .collect()
}

fn is_restart(session: &PlaySession, status: &PlayerStatus) -> bool {
    let new_pos = duration_to_ms(status.position);
    let Some(prev_pos) = session.last_position_ms else {
        return false;
    };
    if new_pos > RESTART_AT_MS || prev_pos <= new_pos.saturating_add(RESTART_AT_MS) {
        return false;
    }
    let near_end = session.duration_ms > 0
        && prev_pos.saturating_add(RESTART_END_SLACK_MS) >= session.duration_ms;
    near_end || session.last_state == PlayerState::Ended
}

fn note_progress(
    coverage: &mut Vec<(u64, u64)>,
    prev_pos: u64,
    prev_at: Instant,
    pos: u64,
    now: Instant,
) {
    let wall_ms = duration_to_ms(now.saturating_duration_since(prev_at));
    let slop = SEEK_SLOP_MS.max(wall_ms / 5);
    if pos.saturating_add(slop) < prev_pos {
        return;
    }
    let advanced = pos.saturating_sub(prev_pos);
    if advanced > wall_ms.saturating_add(slop) {
        return;
    }
    add_coverage(coverage, prev_pos, pos);
}

fn add_coverage(ranges: &mut Vec<(u64, u64)>, start: u64, end: u64) {
    if end <= start {
        return;
    }
    // Common case during linear playback: extend the trailing range in place without allocating.
    if let Some(last) = ranges.last_mut()
        && start >= last.0
        && start <= last.1
    {
        last.1 = last.1.max(end);
        return;
    }
    ranges.push((start, end));
    ranges.sort_unstable_by_key(|range| range.0);
    let mut write = 0usize;
    for read in 1..ranges.len() {
        let (s, e) = ranges[read];
        if s <= ranges[write].1 {
            ranges[write].1 = ranges[write].1.max(e);
        } else {
            write += 1;
            ranges[write] = (s, e);
        }
    }
    ranges.truncate(write + 1);
}

fn covered_ms(ranges: &[(u64, u64)]) -> u64 {
    ranges
        .iter()
        .map(|(start, end)| end.saturating_sub(*start))
        .sum()
}
