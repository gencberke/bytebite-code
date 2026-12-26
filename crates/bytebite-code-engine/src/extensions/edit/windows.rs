//! Publish a single reviewed native config. Pin both directories, deny active
//! writers, and retain the displaced file until its identity has been checked.
use super::*;
use bytebite_code_checkpoint::workspace_tree::ReplacementError;
use std::fs::{self, File};

impl Source {
    pub(super) fn publish(
        &self,
        change: &ExtensionChange,
        storage: &Path,
        root: &OpenWorkspace,
        old: Option<&str>,
        next: &str,
        still_bound: impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let relative = Path::new(self.relative);
        let parent = relative.parent().ok_or(STALE)?;
        let path = self.root.join(relative);
        let dir = self.root.join(parent);
        let data = OpenWorkspace::open(storage).map_err(|_| WRITE)?;
        let staging = storage.join("extension-changes");
        let _pin = bytebite_code_runtime::private_directory(&staging)?;
        data.verify().map_err(|_| WRITE)?;
        if !data
            .identity()
            .map_err(|_| WRITE)?
            .same_volume(root.identity().map_err(|_| STALE)?)
        {
            return Err(
                "The configuration is on a different volume. Edit it in the harness.".into(),
            );
        }
        still_bound()?;
        let create = !parent.as_os_str().is_empty()
            && matches!(root.entry(parent, true), Err(Error::Missing));
        if create {
            if parent.components().count() != 1 || self.project.is_none() || old.is_some() {
                return Err(STALE.into());
            }
            // Only create this single, fixed adapter directory under the pinned root.
            self.current(root, change)?;
            fs::create_dir(&dir).map_err(|_| WRITE)?;
        }
        let folder = OpenWorkspace::open(&dir).map_err(|_| STALE)?;
        let mut writer = tempfile::Builder::new()
            .prefix("settings-")
            .make_in(&staging, |p| {
                File::options().write(true).create_new(true).open(p)
            })
            .map_err(|_| WRITE)?;
        writer
            .write_all(next.as_bytes())
            .and_then(|_| writer.as_file().sync_all())
            .map_err(|_| WRITE)?;
        let staged = writer.into_temp_path();
        let original = if old.is_some() {
            let name = relative.file_name().ok_or(STALE)?;
            let revision = root.entry(relative, false).map_err(|_| STALE)?.revision;
            Some(
                folder
                    .guard_replacement(name, revision)
                    .map_err(|_| STALE)?,
            )
        } else {
            None
        };
        if !create {
            self.current(root, change)?;
        } else {
            root.verify().map_err(|_| STALE)?;
            if self
                .alternatives
                .iter()
                .any(|p| !matches!(root.entry(Path::new(p), false), Err(Error::Missing)))
            {
                return Err(STALE.into());
            }
        }
        folder.verify().map_err(|_| STALE)?;
        still_bound()?;
        let Some(original) = original else {
            // The first save may never displace a concurrent creator.
            staged.persist_noclobber(path).map_err(|_| STALE)?;
            return Ok(());
        };
        original.publish(&staged).map_err(|error| match error {
            ReplacementError::Write => WRITE.to_owned(),
            ReplacementError::Recovery(name) => format!(
                "A concurrent change or an interrupted replacement left a copy in the app data folder under extension-changes/{name}. Review it before retrying."
            ),
        })
    }
}
