//! Keep only verified file identities and playback offsets across unmounts.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Clone, PartialEq, Eq)]
pub(in crate::media) struct Recording {
    binding: String,
    path: String,
    revision: String,
}

impl Recording {
    pub(in crate::media) fn new(binding: &str, path: &str, revision: &str) -> Self {
        Self {
            binding: binding.into(),
            path: path.into(),
            revision: revision.into(),
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::media) struct Bookmarks(Arc<Mutex<VecDeque<(Recording, Duration)>>>);

impl Bookmarks {
    pub(in crate::media) fn resume(&self, recording: &Recording) -> Duration {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(key, _)| key == recording)
            .map_or(Duration::ZERO, |(_, time)| *time)
    }

    pub(super) fn save(&self, recording: &Recording, time: Duration) {
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = entries.iter().position(|(key, _)| key == recording) {
            if !time.is_zero() {
                entries[index].1 = time;
                return;
            }
            entries.remove(index);
        } else if !time.is_zero() {
            entries.push_front((recording.clone(), time));
            entries.truncate(64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_offset_survives_handoff_only_for_the_verified_recording() {
        let bookmarks = Bookmarks::default();
        let clip = Recording::new("root", "track", "rev");
        let at = Duration::from_secs(42);
        bookmarks.save(&clip, at);
        let next = bookmarks.clone();
        for different in [
            Recording::new("other", "track", "rev"),
            Recording::new("root", "copy", "rev"),
            Recording::new("root", "track", "changed"),
        ] {
            assert_eq!(next.resume(&different), Duration::ZERO);
        }
        assert_eq!(next.resume(&clip), at);
        next.save(&clip, Duration::ZERO);
        assert_eq!(bookmarks.resume(&clip), Duration::ZERO);
    }
}
