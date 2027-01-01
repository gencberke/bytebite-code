//! Fixed device-local preferences beside the owned profile.
use crate::{activity::ActivityFilters, host::Host};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::PathBuf,
};
use uuid::Uuid;

const LAYOUT: &str = "window-layout.json";
const FILTERS: &str = "activity-filters.json";
const MAX_BYTES: usize = 1024 * 1024;

pub struct DevicePreferences {
    directory: PathBuf,
}

impl Host {
    pub fn device_preferences(&self) -> DevicePreferences {
        DevicePreferences {
            directory: self.directory.clone(),
        }
    }
}

// Preserve the nested GPUI bounds JSON without depending on the UI toolkit.
#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct SavedOrigin {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct SavedSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct SavedBounds {
    pub origin: SavedOrigin,
    pub size: SavedSize,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct SavedFrame {
    pub display: Option<Uuid>,
    pub bounds: SavedBounds,
    pub maximized: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct SavedLayout {
    pub frame: Option<SavedFrame>,
    pub sidebar: bool,
    pub sidebar_width: f32,
    pub panel_width: f32,
    pub collapsed: HashSet<String>,
}

impl Default for SavedLayout {
    fn default() -> Self {
        Self {
            frame: None,
            sidebar: true,
            sidebar_width: 280.,
            panel_width: 480.,
            collapsed: HashSet::new(),
        }
    }
}

impl DevicePreferences {
    #[cfg(feature = "test-support")]
    pub fn temporary() -> (Self, impl Drop) {
        let dir = tempfile::tempdir().unwrap();
        (
            Self {
                directory: dir.path().to_owned(),
            },
            dir,
        )
    }

    pub fn layout(&self) -> SavedLayout {
        self.read(LAYOUT)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_layout(&self, layout: &SavedLayout) -> io::Result<()> {
        self.replace(LAYOUT, &serde_json::to_vec(layout)?)
    }

    pub fn audio_volume(&self) -> Option<u32> {
        serde_json::from_slice::<u32>(&self.read("audio-volume.json")?)
            .ok()
            .filter(|level| *level <= 100)
    }

    pub fn save_audio_volume(&self, level: u32) -> io::Result<()> {
        self.replace("audio-volume.json", &serde_json::to_vec(&level)?)
    }

    pub fn filters(&self) -> ActivityFilters {
        self.read(FILTERS)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|text| ActivityFilters::from_storage_json(&text))
            .unwrap_or_default()
    }

    pub fn save_filters(&self, f: &ActivityFilters) -> io::Result<()> {
        let value = serde_json::json!({
            "filters": {
                "status": f.status,
                "project": f.project,
                "provider": f.provider,
                "worktree": f.worktree,
                "read": f.read,
                "date": f.date,
                "environment": f.environment,
            }
        });
        self.replace(FILTERS, &serde_json::to_vec(&value)?)
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let path = self.directory.join(name);
        let metadata = fs::symlink_metadata(&path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return None;
        }
        fs::read(path).ok()
    }

    fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > MAX_BYTES {
            return Err(io::Error::other("Device preferences are too large."));
        }
        let mut file = tempfile::NamedTempFile::new_in(&self.directory)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        file.persist(self.directory.join(name))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_layout_and_filters_survive_oversized_replacements() {
        let directory = tempfile::tempdir().unwrap();
        let preferences = DevicePreferences {
            directory: directory.path().to_owned(),
        };
        let layout = directory.path().join("window-layout.json");
        let filters = directory.path().join("activity-filters.json");
        fs::write(
            &layout,
            r#"{"frame":{"display":"00000000-0000-0000-0000-000000000000",
            "bounds":{"origin":{"x":-12.5,"y":70},"size":{"width":1000,"height":800}},
            "maximized":true},"sidebar":false}"#,
        )
        .unwrap();
        fs::write(
            &filters,
            r#"{"filters":{"status":["working"],"environment":["local"]}}"#,
        )
        .unwrap();
        let mut saved = preferences.layout();
        assert_eq!(saved.frame.unwrap().display, Some(Uuid::nil()));
        assert_eq!(saved.frame.unwrap().bounds.origin.x, -12.5);
        assert_eq!(saved.panel_width, 480.);
        saved
            .collapsed
            .insert("projects:".to_owned() + &"x".repeat(MAX_BYTES));
        assert!(preferences.save_layout(&saved).is_err());
        assert!(!preferences.layout().sidebar);
        let mut selected = preferences.filters();
        assert_eq!(selected.environment, ["local"]);
        selected.project.push("x".repeat(MAX_BYTES));
        assert!(preferences.save_filters(&selected).is_err());
        assert_eq!(preferences.filters().status, ["working"]);
    }
}
