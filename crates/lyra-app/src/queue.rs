//! The play queue: an ordered list of tracks, a cursor, shuffle and repeat. Pure data, no I/O.

use lyra_core::Track;
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn cycle(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Queue {
    tracks: Vec<Track>,
    // Suggestions become history only when reached. Manual additions always precede them.
    suggested: VecDeque<Track>,
    /// Play order: indices into `tracks`.
    order: Vec<usize>,
    /// Position in `order`.
    pos: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
    seed: u64,
}

impl Queue {
    /// Replaces the queue with `tracks`, starting at `start` (shuffled after it when `shuffle`).
    pub fn set(&mut self, tracks: Vec<Track>, start: usize, shuffle: bool) {
        self.suggested.clear();
        self.tracks = tracks;
        self.shuffle = shuffle;
        let start = start.min(self.tracks.len().saturating_sub(1));
        self.order = (0..self.tracks.len()).collect();
        if self.tracks.is_empty() {
            self.pos = None;
            return;
        }
        if shuffle {
            self.order.retain(|&i| i != start);
            self.shuffle_order();
            self.order.insert(0, start);
            self.pos = Some(0);
        } else {
            self.pos = Some(start);
        }
    }

    pub fn current(&self) -> Option<&Track> {
        self.pos
            .and_then(|p| self.order.get(p))
            .map(|&i| &self.tracks[i])
    }

    pub fn remaining(&self) -> usize {
        self.pos.map_or(0, |p| self.order.len() - p - 1)
    }

    /// MusicKit uses up to ten songs, in playback order, when starting AutoPlay.
    pub fn autoplay_seeds(&self) -> Vec<String> {
        self.order[self.order.len().saturating_sub(10)..]
            .iter()
            .map(|&i| &self.tracks[i])
            .filter(|track| !track.is_music_video && !track.id.is_empty())
            .map(|track| track.id.clone())
            .collect()
    }

    pub fn suggestion_count(&self) -> usize {
        self.suggested.len()
    }

    pub fn clear_suggestions(&mut self) {
        self.suggested.clear();
    }

    pub fn suggest(&mut self, tracks: Vec<Track>) -> usize {
        let mut known: HashSet<_> = self
            .tracks
            .iter()
            .chain(&self.suggested)
            .map(|t| t.id.clone())
            .collect();
        let before = self.suggested.len();
        self.suggested.extend(tracks.into_iter().filter(|t| {
            !t.id.trim().is_empty() && !t.is_music_video && known.insert(t.id.clone())
        }));
        self.suggested.len() - before
    }

    pub fn can_next(&self) -> bool {
        let Some(p) = self.pos else { return false };
        p + 1 < self.order.len()
            || !self.suggested.is_empty()
            || (self.repeat != Repeat::Off && !self.order.is_empty())
    }

    pub fn can_prev(&self) -> bool {
        let Some(p) = self.pos else { return false };
        p > 0 || (self.repeat == Repeat::All && !self.order.is_empty())
    }

    /// The next track for the Next button: wraps under `Repeat::All` and `Repeat::One`.
    pub fn next(&mut self) -> Option<&Track> {
        let p = self.pos?;
        if p + 1 < self.order.len() {
            self.pos = Some(p + 1);
        } else if self.repeat != Repeat::Off {
            if self.shuffle {
                self.reshuffle_after_current()?;
            } else {
                self.pos = Some(0);
            }
        } else {
            let track = self.suggested.pop_front()?;
            self.play_last(vec![track]);
            self.pos = Some(p + 1);
        }
        self.current()
    }

    /// The Previous button's target (the caller restarts the track instead when it has played
    /// for more than a few seconds). `None` when the play head does not move, so the caller can
    /// seek to the start instead of reopening the same song.
    pub fn prev(&mut self) -> Option<&Track> {
        let p = self.pos?;
        if p > 0 {
            self.pos = Some(p - 1);
        } else if self.repeat == Repeat::All && self.order.len() > 1 {
            self.pos = Some(self.order.len() - 1);
        } else {
            return None;
        }
        self.current()
    }

    /// What plays when the current track ends on its own.
    pub fn on_ended(&mut self) -> Option<&Track> {
        if self.repeat == Repeat::One {
            return self.current();
        }
        self.next()
    }

    /// Tracks after the current one, in play order (for prefetch and Up Next).
    pub fn upcoming(&self, n: usize) -> Vec<Track> {
        let Some(p) = self.pos else { return Vec::new() };
        let mut out: Vec<Track> = self
            .order
            .iter()
            .skip(p + 1)
            .take(n)
            .map(|&i| self.tracks[i].clone())
            .collect();
        if self.repeat == Repeat::Off {
            out.extend(self.suggested.iter().take(n - out.len()).cloned());
            return out;
        }
        if out.len() >= n {
            return out;
        }
        // Repeat one replays the current song when it ends. Show that when nothing else follows,
        // so Up Next is not empty on the last track of a looping song.
        if self.repeat == Repeat::One {
            if out.is_empty()
                && let Some(cur) = self.current()
            {
                out.push(cur.clone());
            }
            return out;
        }
        // Repeat all. A shuffled cycle does not wrap this order: the song that just finished
        // is reshuffled to the end of a new cycle, so listing `order[0..]` would be a lie.
        if self.shuffle {
            if out.is_empty()
                && let Some((order, pos, _)) = self.planned_shuffle()
            {
                out.extend(
                    order
                        .iter()
                        .skip(pos)
                        .take(n)
                        .map(|&i| self.tracks[i].clone()),
                );
            }
            return out;
        }
        out.extend(
            self.order
                .iter()
                .take(n - out.len())
                .map(|&i| self.tracks[i].clone()),
        );
        out
    }

    /// Jumps to the `k`th upcoming track (0 = the next one). `None` when `k` is not in
    /// [`Self::upcoming`], so a click cannot restart the song that is already playing.
    pub fn jump_upcoming(&mut self, k: usize) -> Option<&Track> {
        let p = self.pos?;
        let len = self.order.len();
        if len == 0 {
            return None;
        }
        let after = len - p - 1;
        if k < after {
            self.pos = Some(p + 1 + k);
            return self.current();
        }
        let into = k - after;
        match self.repeat {
            Repeat::Off => {
                if into >= self.suggested.len() {
                    return None;
                }
                let reached = self.suggested.drain(..=into).collect();
                self.play_last(reached);
                self.pos = Some(p + 1 + k);
                self.current()
            }
            Repeat::One => {
                if after == 0 && into == 0 {
                    self.current()
                } else {
                    None
                }
            }
            Repeat::All if self.shuffle => {
                if after != 0 {
                    return None;
                }
                let (order, pos, seed) = self.planned_shuffle()?;
                let dest = pos + into;
                if dest >= order.len() {
                    return None;
                }
                self.order = order;
                self.seed = seed;
                self.pos = Some(dest);
                self.current()
            }
            Repeat::All => {
                if into < len {
                    self.pos = Some(into);
                    self.current()
                } else {
                    None
                }
            }
        }
    }

    fn remove_promoted(&mut self, tracks: &[Track]) {
        self.suggested
            .retain(|s| !tracks.iter().any(|t| t.id == s.id));
    }

    /// Puts `tracks` right after the current one, in the order given. The same song may already
    /// be queued: each copy is its own entry.
    pub fn play_next(&mut self, tracks: Vec<Track>) {
        self.remove_promoted(&tracks);
        let at = self.pos.map_or(self.order.len(), |p| p + 1);
        let start = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.splice(at..at, start..self.tracks.len());
    }

    pub fn track_ids(&self) -> Vec<String> {
        self.tracks.iter().map(|track| track.id.clone()).collect()
    }

    /// Adds `tracks` at the end of the queue, in the order given.
    pub fn play_last(&mut self, tracks: Vec<Track>) {
        self.remove_promoted(&tracks);
        let start = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.extend(start..self.tracks.len());
    }

    /// Turns shuffle on or off, keeping the current track playing.
    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        let Some(p) = self.pos else { return };
        let cur = self.order[p];
        if on {
            self.order = (0..self.tracks.len()).filter(|&i| i != cur).collect();
            self.shuffle_order();
            self.order.insert(0, cur);
            self.pos = Some(0);
        } else {
            self.order = (0..self.tracks.len()).collect();
            self.pos = Some(cur);
        }
    }

    fn shuffle_order(&mut self) {
        shuffle_indices(&mut self.order, &mut self.seed, self.tracks.len());
    }

    /// New shuffle cycle after `current` finishes. The song that just ended sits at index 0 so
    /// Previous can return to it, and again at the end so this cycle still plays it. The play
    /// head starts at 1 (or 0 when it is the only song) so it is not repeated immediately.
    fn planned_shuffle(&self) -> Option<(Vec<usize>, usize, u64)> {
        let p = self.pos?;
        if self.order.is_empty() {
            return None;
        }
        let cur = self.order[p];
        let mut rest: Vec<usize> = (0..self.tracks.len()).filter(|&i| i != cur).collect();
        let mut seed = self.seed;
        shuffle_indices(&mut rest, &mut seed, self.tracks.len());
        if rest.is_empty() {
            return Some((vec![cur], 0, seed));
        }
        let mut order = Vec::with_capacity(rest.len() + 2);
        order.push(cur);
        order.extend(rest);
        order.push(cur);
        Some((order, 1, seed))
    }

    fn reshuffle_after_current(&mut self) -> Option<usize> {
        let (order, pos, seed) = self.planned_shuffle()?;
        self.order = order;
        self.seed = seed;
        self.pos = Some(pos);
        Some(pos)
    }
}

fn shuffle_indices(order: &mut [usize], seed: &mut u64, track_len: usize) {
    // xorshift64*: deterministic per queue, plenty for a playlist.
    if *seed == 0 {
        *seed = 0x9E37_79B9_7F4A_7C15 ^ (track_len as u64).wrapping_mul(0x2545_F491_4F6C_DD1D);
    }
    for i in (1..order.len()).rev() {
        *seed ^= *seed >> 12;
        *seed ^= *seed << 25;
        *seed ^= *seed >> 27;
        let r = seed.wrapping_mul(0x2545_F491_4F6C_DD1D);
        order.swap(i, (r % (i as u64 + 1)) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracks(n: usize) -> Vec<Track> {
        (0..n)
            .map(|i| Track {
                id: format!("t{i}"),
                ..Default::default()
            })
            .collect()
    }
    fn id(q: &Queue) -> &str {
        &q.current().unwrap().id
    }

    #[test]
    fn plays_in_order_and_stops_at_the_end() {
        let mut q = Queue::default();
        q.set(tracks(3), 1, false);
        assert_eq!(id(&q), "t1");
        assert_eq!(q.next().unwrap().id, "t2");
        assert!(q.next().is_none());
        assert_eq!(q.prev().unwrap().id, "t1");
    }

    #[test]
    fn repeat_all_wraps_and_repeat_one_replays() {
        let mut q = Queue::default();
        q.set(tracks(2), 1, false);
        q.repeat = Repeat::All;
        assert_eq!(q.next().unwrap().id, "t0");
        q.repeat = Repeat::One;
        assert_eq!(q.on_ended().unwrap().id, "t0");
    }

    #[test]
    fn shuffle_keeps_the_current_track_and_visits_every_track_once() {
        let mut q = Queue::default();
        q.set(tracks(8), 3, true);
        assert_eq!(id(&q), "t3");
        let mut seen = vec![q.current().unwrap().id.clone()];
        while let Some(t) = q.next() {
            seen.push(t.id.clone());
        }
        let last = seen.last().unwrap().clone();
        seen.sort();
        assert_eq!(seen, (0..8).map(|i| format!("t{i}")).collect::<Vec<_>>());
        q.set_shuffle(false);
        assert_eq!(id(&q), last, "turning shuffle off keeps the playing track");
    }

    #[test]
    fn autoplay_uses_the_last_ten_in_play_order() {
        let mut q = Queue::default();
        q.set(tracks(15), 0, false);
        assert_eq!(
            q.autoplay_seeds(),
            (5..15).map(|i| format!("t{i}")).collect::<Vec<_>>()
        );
        q.set_shuffle(true);
        let ordered = q.upcoming(14);
        assert_eq!(
            q.autoplay_seeds(),
            ordered[4..]
                .iter()
                .map(|t| t.id.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn upcoming_lists_what_follows() {
        let mut q = Queue::default();
        q.set(tracks(4), 1, false);
        let up: Vec<_> = q.upcoming(2).into_iter().map(|t| t.id).collect();
        assert_eq!(up, ["t2", "t3"]);
    }

    #[test]
    fn play_next_and_play_last_queue_copies_around_the_current_track() {
        let mut q = Queue::default();
        q.set(tracks(3), 1, false);
        let extra = tracks(1);
        q.play_next(extra.clone());
        q.play_last(extra.clone());
        q.play_next(tracks(2)[1..].to_vec());
        let ids: Vec<String> = q.upcoming(10).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["t1", "t0", "t2", "t0"]);
        assert_eq!(id(&q), "t1");
        assert_eq!(q.next().map(|t| t.id.clone()).as_deref(), Some("t1"));
    }

    #[test]
    fn can_next_and_can_prev_reflect_bounds_and_repeat() {
        let mut q = Queue::default();
        assert!(!q.can_next());
        assert!(!q.can_prev());

        q.set(tracks(2), 0, false);
        assert!(q.can_next());
        assert!(!q.can_prev());

        assert!(q.next().is_some());
        assert!(!q.can_next());
        assert!(q.can_prev());

        q.repeat = Repeat::All;
        assert!(q.can_next());
        assert!(q.can_prev());

        q.set(tracks(2), 0, false);
        q.repeat = Repeat::All;
        assert!(q.can_next());
        assert!(q.can_prev());

        q.repeat = Repeat::One;
        assert!(q.can_next());
        assert!(!q.can_prev());
    }

    #[test]
    fn previous_at_the_start_does_not_pretend_to_move() {
        let mut q = Queue::default();
        q.set(tracks(3), 0, false);
        assert!(q.prev().is_none());
        assert_eq!(id(&q), "t0");

        q.repeat = Repeat::All;
        assert_eq!(q.prev().unwrap().id, "t2");
    }

    #[test]
    fn repeat_all_jump_follows_the_wrap_up_next_shows() {
        let mut q = Queue::default();
        q.set(tracks(3), 2, false);
        q.repeat = Repeat::All;
        let up: Vec<_> = q.upcoming(2).into_iter().map(|t| t.id).collect();
        assert_eq!(up, ["t0", "t1"]);
        assert_eq!(q.jump_upcoming(0).unwrap().id, "t0");

        q.set(tracks(3), 2, false);
        q.repeat = Repeat::All;
        assert_eq!(q.jump_upcoming(1).unwrap().id, "t1");
        assert!(
            q.jump_upcoming(5).is_none(),
            "a click past Up Next must not restart the current song"
        );
        assert_eq!(id(&q), "t1");
    }

    #[test]
    fn repeat_one_on_the_last_track_shows_itself_as_next() {
        let mut q = Queue::default();
        q.set(tracks(2), 1, false);
        q.repeat = Repeat::One;
        let up: Vec<_> = q.upcoming(2).into_iter().map(|t| t.id).collect();
        assert_eq!(up, ["t1"]);
        assert_eq!(q.jump_upcoming(0).unwrap().id, "t1");
        assert_eq!(q.on_ended().unwrap().id, "t1");
    }

    #[test]
    fn shuffle_repeat_plays_every_track_each_cycle_and_up_next_matches() {
        let mut q = Queue::default();
        q.set(tracks(5), 0, true);
        q.repeat = Repeat::All;
        for _ in 0..4 {
            q.next().unwrap();
        }
        let ended = id(&q).to_string();
        let predicted: Vec<_> = q.upcoming(5).into_iter().map(|t| t.id).collect();
        assert_eq!(predicted.len(), 5, "Up Next dropped songs: {predicted:?}");
        assert_ne!(
            predicted[0], ended,
            "shuffle repeat listed an immediate replay"
        );

        let mut played = Vec::new();
        for _ in 0..5 {
            played.push(q.next().unwrap().id.clone());
        }
        assert_eq!(
            played, predicted,
            "Up Next did not match what actually played"
        );
        let mut sorted = played.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(
            sorted,
            (0..5).map(|i| format!("t{i}")).collect::<Vec<_>>(),
            "shuffle repeat skipped a song: {played:?}"
        );
    }
}
