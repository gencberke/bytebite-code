//! Only verified offsets survive unmounts. Chat clocks live for one mounted workspace.
use super::Position;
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

// The original link can differ from Reader's normalized path. It names a
// label only. A fresh Play always resolves and verifies the file again.
#[derive(Default)]
pub(in crate::media) struct PausedClocks(VecDeque<(String, Arc<Recording>, Position)>);

impl PausedClocks {
    pub(in crate::media) fn get(&self, link: &str) -> Option<Position> {
        self.0
            .iter()
            .find(|(path, _, _)| path == link)
            .map(|(_, _, pos)| *pos)
    }

    pub(in crate::media) fn forget(&mut self, link: &str) {
        self.0.retain(|(path, _, _)| path != link);
    }

    pub(in crate::media) fn verified(&mut self, recording: &Recording) {
        self.0.retain(|(_, old, _)| {
            old.binding == recording.binding
                && (old.path != recording.path || old.revision == recording.revision)
        });
    }

    pub(in crate::media) fn pause(
        &mut self,
        link: String,
        recording: Arc<Recording>,
        pos: Position,
    ) {
        self.forget(&link);
        self.0.push_front((link, recording, pos));
        self.0.truncate(64);
    }
}

// A link may cancel its own previous offset while opening. Only the verified
// recording identity can authorize resuming from that offset.
pub(super) struct Bookmark {
    pub recording: Arc<Recording>,
    pub session: String,
    pub link: String,
}

type Entries = VecDeque<(Arc<Bookmark>, Duration)>;

#[derive(Clone, Default)]
pub(in crate::media) struct Bookmarks(Arc<Mutex<Entries>>);

impl Bookmarks {
    pub(in crate::media) fn resume(&self, recording: &Recording) -> Duration {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(key, _)| key.recording.as_ref() == recording)
            .map_or(Duration::ZERO, |(_, time)| *time)
    }

    pub(in crate::media) fn restart(
        &self,
        session: &str,
        link: &str,
        recording: Option<&Recording>,
    ) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(key, _)| {
                if let Some(verified) = recording {
                    key.recording.as_ref() != verified
                } else {
                    key.session != session || key.link != link
                }
            });
    }

    pub(super) fn save(&self, target: &Arc<Bookmark>, time: Duration) {
        let mut entries = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = entries
            .iter()
            .position(|(key, _)| key.recording == target.recording)
        {
            if !time.is_zero() {
                entries[index] = (target.clone(), time);
                return;
            }
            entries.remove(index);
        } else if !time.is_zero() {
            entries.push_front((target.clone(), time));
            entries.truncate(64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_clock_survives_a_different_clip_but_not_a_replaced_file_or_workspace() {
        let mut clocks = PausedClocks::default();
        let a = Recording::new("root", "a.wav", "one");
        let b = Recording::new("root", "b.wav", "one");
        let pos = Position {
            seconds: 42.,
            duration: Some(90.),
        };
        clocks.pause("./a.wav".into(), Arc::new(a), pos);
        clocks.verified(&b);
        let paused = clocks.get("./a.wav").unwrap();
        assert_eq!((paused.seconds, paused.duration), (42., Some(90.)));
        assert!(clocks.get("b.wav").is_none());
        clocks.pause("b.wav".into(), Arc::new(b), pos);
        clocks.verified(&Recording::new("root", "a.wav", "two"));
        assert!(clocks.get("./a.wav").is_none());
        assert!(clocks.get("b.wav").is_some());
        clocks.verified(&Recording::new("another", "other.wav", "one"));
        assert!(clocks.get("b.wav").is_none());
    }

    #[test]
    fn playback_offset_survives_handoff_only_for_the_verified_recording() {
        let bookmarks = Bookmarks::default();
        let clip = Recording::new("root", "track", "rev");
        let at = Duration::from_secs(42);
        let target = Arc::new(Bookmark {
            recording: Arc::new(clip.clone()),
            session: "A".into(),
            link: "./track".into(),
        });
        bookmarks.save(&target, at);
        let next = bookmarks.clone();
        for different in [
            Recording::new("other", "track", "rev"),
            Recording::new("root", "copy", "rev"),
            Recording::new("root", "track", "changed"),
        ] {
            assert_eq!(next.resume(&different), Duration::ZERO);
        }
        assert_eq!(next.resume(&clip), at);
        next.restart("B", "./track", None);
        assert_eq!(bookmarks.resume(&clip), at);
        next.restart("A", "./track", None);
        assert_eq!(bookmarks.resume(&clip), Duration::ZERO);
        bookmarks.save(&target, at);
        next.save(&target, Duration::ZERO);
        assert_eq!(bookmarks.resume(&clip), Duration::ZERO);
    }
}
