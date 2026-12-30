//! Write through a pinned parent. Never follow a project's config symlinks,
//! truncate a live file, or copy raw configuration through the webview.
use super::*;
use bytebite_code_contracts::ExtensionEdit;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
use rustix::fs::{self, AtFlags, Mode, OFlags};
use std::io::Write;
#[cfg(unix)]
use std::{fs::File, os::unix::fs::MetadataExt};
const WRITE: &str = "Could not save the native configuration. Check the folder permissions.";
const VERIFY: &str = "The file may have changed. Refresh Extensions before retrying.";

impl Source {
    // A native preference refers to an existing, compatible source. Derive
    // the path here and revalidate both sides before replacing the config.
    pub(super) fn assignment(
        &self,
        edit: &ExtensionEdit,
        sources: &BTreeMap<String, Source>,
    ) -> Result<Option<PathBuf>, String> {
        let Format::Config(_, Some(writer)) = self.format else {
            return Err(STALE.into());
        };
        let name = match edit {
            ExtensionEdit::AddServer { name, .. }
            | ExtensionEdit::CopyServer { name, .. }
            | ExtensionEdit::RemoveServer { name }
            | ExtensionEdit::SetEnabled { name, .. }
            | ExtensionEdit::BlockServer { name, .. }
            | ExtensionEdit::ProjectPlugin { name, .. }
            | ExtensionEdit::LinkSkill { name, .. }
            | ExtensionEdit::UnlinkSkill { name, .. }
            | ExtensionEdit::RemoveSkill { name, .. }
            | ExtensionEdit::SkillRule { name, .. } => name,
        };
        if name.eq_ignore_ascii_case(AGENT_SERVER)
            || name.trim().is_empty()
            || name.len() > 256
            || name.chars().any(char::is_control)
        {
            return Err(STALE.into());
        }
        let allowed = match edit {
            ExtensionEdit::SetEnabled {
                extension: ExtensionKind::Plugin,
                ..
            } => !matches!(
                writer.kind,
                WriterKind::Servers | WriterKind::ProjectServers
            ),
            ExtensionEdit::SetEnabled {
                extension: ExtensionKind::McpServer,
                ..
            } => matches!(writer.kind, WriterKind::Servers | WriterKind::Codex),
            ExtensionEdit::SetEnabled { .. } => false,
            // Resolved to an addition before it is checked against its target.
            ExtensionEdit::CopyServer { .. }
            | ExtensionEdit::LinkSkill { .. }
            | ExtensionEdit::UnlinkSkill { .. }
            | ExtensionEdit::RemoveSkill { .. } => false,
            ExtensionEdit::AddServer { .. } | ExtensionEdit::RemoveServer { .. } => matches!(
                writer.kind,
                WriterKind::Servers
                    | WriterKind::ProjectServers
                    | WriterKind::Codex
                    | WriterKind::UserServers
            ),
            ExtensionEdit::BlockServer { .. } => writer.kind == WriterKind::ProjectPlugins,
            ExtensionEdit::ProjectPlugin { .. } => {
                matches!(writer.kind, WriterKind::ProjectPlugins | WriterKind::Codex)
            }
            ExtensionEdit::SkillRule { .. } => writer.skill_rules.is_some(),
        };
        if !allowed {
            return Err(STALE.into());
        }
        if self.project.is_some()
            && self.readers.len() > 1
            && matches!(
                edit,
                ExtensionEdit::SetEnabled {
                    extension: ExtensionKind::Plugin,
                    enabled: true,
                    ..
                } | ExtensionEdit::ProjectPlugin {
                    enabled: Some(true),
                    ..
                }
            )
        {
            return Err("This project is shared by multiple profiles. Verify the marketplace in each profile before enabling it in the harness.".into());
        }
        let related = |id: &str| {
            sources
                .get(id)
                .filter(|other| {
                    !other.ambiguous && self.readers.iter().any(|id| other.readers.contains(id))
                })
                .ok_or(STALE)
        };
        match edit {
            ExtensionEdit::ProjectPlugin {
                profile,
                profile_revision,
                name,
                ..
            }
            | ExtensionEdit::BlockServer {
                declaration: profile,
                source_revision: profile_revision,
                name,
                ..
            } => {
                let origin = related(profile)?;
                let Format::Config(read, Some(other)) = origin.format else {
                    return Err(STALE.into());
                };
                let kind = if matches!(edit, ExtensionEdit::BlockServer { .. }) {
                    if self.project.is_none()
                        || self.project != origin.project
                        || other.kind != WriterKind::ProjectServers
                    {
                        return Err(STALE.into());
                    }
                    ExtensionKind::McpServer
                } else {
                    if self.project.is_none()
                        || origin.project.is_some()
                        || !matches!(
                            (writer.kind, other.kind),
                            (WriterKind::Codex, WriterKind::Codex)
                                | (WriterKind::ProjectPlugins, WriterKind::ProfilePlugins)
                        )
                    {
                        return Err(STALE.into());
                    }
                    ExtensionKind::Plugin
                };
                let root = OpenWorkspace::open(&origin.root).map_err(|_| STALE)?;
                let mut remaining = LIMIT;
                let text = origin.read_text(&root, &mut remaining).map_err(|_| STALE)?;
                if origin.revision(&root, Some(&text)).map_err(|_| STALE)? != *profile_revision
                    || !read(&text).ok_or(STALE)?.iter().any(|e| {
                        e.kind == kind
                            && e.name == *name
                            && (kind != ExtensionKind::Plugin || e.enabled.is_some())
                    })
                {
                    return Err(STALE.into());
                }
                Ok(None)
            }
            ExtensionEdit::SkillRule {
                directory,
                name,
                revision,
                ..
            } => {
                // A harness can turn a profile Skill off before a link brings it there.
                let origin = related(directory).or_else(|_| {
                    sources
                        .get(directory)
                        .filter(|other| !other.ambiguous && other.project.is_none())
                        .ok_or(STALE)
                })?;
                if self.project.is_some() {
                    return Err(STALE.into());
                }
                let skill = origin.reviewed_skill(name, revision)?;
                Ok(match writer.skill_rules {
                    Some(SkillRules::Paths(_)) => Some(skill.path),
                    _ => None,
                })
            }
            _ => Ok(None),
        }
    }

    pub(super) fn check_server_key(
        &self,
        others: &BTreeMap<String, Source>,
        name: &str,
        adding: Option<&str>,
    ) -> Result<(), String> {
        let mut budget = 16 * LIMIT;
        for source in std::iter::once(self).chain(others.values()) {
            let Format::Config(read, _) = source.format else {
                continue;
            };
            if !source.readers.iter().any(|id| self.readers.contains(id)) {
                continue;
            }
            if self.project.is_some()
                && source.project.is_some()
                && !self.root.starts_with(&source.root)
                && !source.root.starts_with(&self.root)
            {
                continue;
            }
            if !source.root.try_exists().map_err(|_| STALE)? {
                continue;
            }
            let Ok(root) = OpenWorkspace::open(&source.root) else {
                return Err(STALE.into());
            };
            let text = match source.read_text(&root, &mut budget) {
                Ok(text) => text,
                Err(Error::Missing) => continue,
                // A new entry gets a unique key, so an unreadable harness file cannot collide.
                Err(_) if source.harness_owned() && !std::ptr::eq(self, source) => continue,
                Err(_) => return Err(STALE.into()),
            };
            let target = std::ptr::eq(self, source);
            let own = adding.is_none() && target;
            let entries = read(&text).ok_or(STALE)?;
            // Another file may declare the same server under this name. One file needs it once.
            let same = |entry: &LocalExtension| {
                adding.is_some_and(|url| entry.address.as_deref() == Some(url))
            };
            if target && entries.iter().any(same) {
                return Err("This configuration already has this server.".into());
            }
            if entries.iter().any(|entry| {
                entry.kind == ExtensionKind::McpServer
                    && !same(entry)
                    && ((!own && entry.name.eq_ignore_ascii_case(name))
                        || entry
                            .name
                            .split_once("--bb-")
                            .is_some_and(|(base, _)| base.eq_ignore_ascii_case(name)))
            }) {
                return Err("A server with that name already exists in a related configuration. Choose a different name.".into());
            }
        }
        Ok(())
    }
    pub(super) fn current(
        &self,
        root: &OpenWorkspace,
        change: &ExtensionChange,
    ) -> Result<Option<String>, String> {
        let mut remaining = LIMIT;
        let text = match self.read_text(root, &mut remaining) {
            Ok(text) => Some(text),
            Err(Error::Missing) => None,
            Err(_) => return Err(STALE.into()),
        };
        if self.revision(root, text.as_deref()).map_err(|_| STALE)? != change.revision {
            return Err(STALE.into());
        }
        Ok(text)
    }

    pub(super) fn apply(
        &self,
        change: &ExtensionChange,
        storage: &Path,
        still_bound: impl Fn() -> Result<(), String>,
        rewrite: impl FnOnce(ConfigWriter, &str) -> Result<Option<String>, &'static str>,
    ) -> Result<Option<String>, String> {
        let Format::Config(_, Some(edit)) = self.format else {
            return Err("This source is read-only.".into());
        };
        let root = OpenWorkspace::open(&self.root).map_err(|_| STALE)?;
        let old = self.current(&root, change)?;
        let Some(next) = rewrite(edit, old.as_deref().unwrap_or_default())? else {
            return Ok(None);
        };
        if next.len() as u64 > LIMIT {
            return Err("The updated configuration would be too large.".into());
        }
        self.publish(change, storage, &root, old.as_deref(), &next, still_bound)?;
        let mut remaining = LIMIT;
        if self.read_text(&root, &mut remaining).map_err(|_| VERIFY)? != next {
            return Err(VERIFY.into());
        }
        if matches!(edit.skill_rules, Some(SkillRules::GuardedNames { .. })) {
            let revision = self.revision(&root, Some(&next)).map_err(|_| VERIFY)?;
            return Ok(Some(revision));
        }
        Ok(None)
    }

    #[cfg(unix)]
    fn publish(
        &self,
        change: &ExtensionChange,
        storage: &Path,
        root: &OpenWorkspace,
        old: Option<&str>,
        next: &str,
        still_bound: impl Fn() -> Result<(), String>,
    ) -> Result<(), String> {
        let path = Path::new(self.relative);
        let parent = path.parent().ok_or(STALE)?;
        let name = path.file_name().ok_or(STALE)?;
        still_bound()?;
        // Config locations are fixed by the adapter, never supplied by the renderer.
        let create_parent = !parent.as_os_str().is_empty()
            && matches!(root.entry(parent, true), Err(Error::Missing));
        if create_parent {
            if parent.components().count() != 1 || self.project.is_none() {
                return Err(STALE.into());
            }
            let base = root.entry(Path::new(""), true).map_err(|_| STALE)?;
            fs::mkdirat(&base.file, parent, Mode::RWXU).map_err(|_| WRITE)?;
        }
        let dir = root.entry(parent, true).map_err(|_| STALE)?.file;
        let pinned = dir.metadata().map_err(|_| STALE)?;
        let original = if old.is_some() {
            Some(root.entry(path, false).map_err(|_| STALE)?.file)
        } else {
            None
        };
        // A staged file or a conflict copy can contain secrets. Never leave
        // either in the repository, where Git and Turn checkpoints can see it.
        let data = OpenWorkspace::open(storage).map_err(|_| WRITE)?;
        let base = data.entry(Path::new(""), true).map_err(|_| WRITE)?.file;
        let private = Path::new("extension-changes");
        match fs::mkdirat(&base, private, Mode::RWXU) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => (),
            Err(_) => return Err(WRITE.into()),
        }
        let staging = data.entry(private, true).map_err(|_| WRITE)?.file;
        let metadata = staging.metadata().map_err(|_| WRITE)?;
        if metadata.dev() != pinned.dev() {
            return Err(
                "The configuration is on a different volume. Edit it in the harness.".into(),
            );
        }
        if metadata.mode() & 0o077 != 0
            || metadata.uid() != base.metadata().map_err(|_| WRITE)?.uid()
        {
            return Err(WRITE.into());
        }
        let temp = format!("{}.toml", uuid::Uuid::new_v4());
        let mut writer = File::from(
            fs::openat(
                &staging,
                temp.as_str(),
                OFlags::CLOEXEC | OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
                Mode::RUSR | Mode::WUSR,
            )
            .map_err(|_| WRITE)?,
        );
        let mut keep = false;
        let mut commit = || -> Result<(), String> {
            if let Some(file) = &original {
                let meta = file.metadata().map_err(|_| STALE)?;
                let new_meta = writer.metadata().map_err(|_| WRITE)?;
                if meta.uid() != new_meta.uid()
                    || meta.gid() != new_meta.gid()
                    || meta.nlink() != 1
                    || meta.mode() & 0o7000 != 0
                    || meta.mode() & 0o200 == 0
                {
                    return Err(
                        "This file has special ownership or permissions. Edit it with the harness."
                            .into(),
                    );
                }
                // Never broaden access if a previous ACL restricted a mode bit.
                // The replacement is private, including in a shared project.
                if meta.mode() & 0o022 != 0 {
                    return Err("Edit this shared writable file with the harness.".into());
                }
            }
            writer
                .write_all(next.as_bytes())
                .and_then(|_| writer.sync_all())
                .map_err(|_| WRITE)?;
            if !create_parent {
                self.current(root, change)?;
            } else {
                root.verify().map_err(|_| STALE)?
            }
            let parent_now = root
                .entry(parent, true)
                .map_err(|_| STALE)?
                .file
                .metadata()
                .map_err(|_| STALE)?;
            let written = writer.metadata().map_err(|_| STALE)?;
            let staged = fs::statat(&staging, temp.as_str(), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|_| STALE)?;
            if (pinned.dev(), pinned.ino()) != (parent_now.dev(), parent_now.ino())
                || written.ino() != staged.st_ino
                || written.nlink() != 1
            {
                return Err(STALE.into());
            }
            still_bound()?;
            if let Some(mut original) = original.as_ref() {
                // The displaced file stays reachable until we know we replaced
                // the exact version that the user reviewed.
                let swap = || {
                    fs::renameat_with(
                        &staging,
                        temp.as_str(),
                        &dir,
                        name,
                        fs::RenameFlags::EXCHANGE,
                    )
                };
                let expected = original.metadata().map_err(|_| STALE)?;
                swap().map_err(|_| WRITE)?;
                keep = true;
                let displaced = fs::statat(&staging, temp.as_str(), AtFlags::SYMLINK_NOFOLLOW)
                    .map_err(|_| VERIFY)?;
                let mut before = String::new();
                let same = expected.ino() == displaced.st_ino
                    && (&mut original)
                        .take(LIMIT + 1)
                        .read_to_string(&mut before)
                        .is_ok()
                    && Some(before.as_str()) == old;
                if !same {
                    let live =
                        fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|_| VERIFY)?;
                    if live.st_ino != written.ino() || swap().is_err() {
                        return Err(format!(
                            "Concurrent file change. The displaced file was kept in the app data folder under extension-changes/{temp}."
                        ));
                    }
                    let restored = fs::statat(&staging, temp.as_str(), AtFlags::SYMLINK_NOFOLLOW)
                        .map_err(|_| VERIFY)?;
                    if restored.st_ino != written.ino() {
                        return Err(format!(
                            "Concurrent file change. The displaced file was kept in the app data folder under extension-changes/{temp}."
                        ));
                    }
                    keep = false;
                    return Err(STALE.into());
                }
                keep = false;
            } else {
                // Creating a first file must never replace a concurrent writer.
                fs::linkat(&staging, temp.as_str(), &dir, name, AtFlags::empty())
                    .map_err(|_| STALE)?;
            }
            Ok(())
        };
        let result = commit();
        if !keep {
            let _ = fs::unlinkat(&staging, temp.as_str(), AtFlags::empty());
        }
        result?;
        dir.sync_all()
            .and_then(|_| staging.sync_all())
            .map_err(|_| VERIFY)?;
        Ok(())
    }
}
