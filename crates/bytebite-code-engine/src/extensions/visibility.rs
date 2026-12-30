//! A temporary, name-wide permission must not change access through another route.
use super::*;

const INCOMPLETE: &str = "Could not check every Skill location. Review the OpenCode permission.";

impl Inventory {
    /// Called before linking and after unlinking, with the destination slot empty.
    /// The caller separately verifies the source Skill and the permission receipt.
    pub(super) fn check_skill_visibility(
        &self,
        guard_id: &str,
        link_id: &str,
        name: &str,
        origin: &str,
        releasing: bool,
    ) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(4);
        if self.projects.len() > MAX_SOURCES {
            return Err(INCOMPLETE.into());
        }
        let mut all = Self {
            providers: self.providers.clone(),
            projects: self.projects.clone(),
            data: self.data.clone(),
        };
        // A removed built-in can still run outside ByteBite.
        all.providers.set_removed([]);
        let mut list = Sources::default();
        if !all.collect(&mut list, deadline, Scope::Configs)
            || !all.collect(&mut list, deadline, Scope::Discovery)
        {
            return Err(INCOMPLETE.into());
        }
        // collect uses is_dir(), which would also hide an inaccessible library.
        if let Some(data) = &self.data {
            let library = data.join("skills");
            match library.symlink_metadata() {
                Ok(info) if info.is_dir() && list.files.contains_key(&skill_id(&library)) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(INCOMPLETE.into()),
            }
        }
        let guard = list.files.get(guard_id).ok_or(STALE)?;
        let link = list.files.get(link_id).ok_or(STALE)?;
        let Format::Config(_, Some(writer)) = guard.format else {
            return Err(STALE.into());
        };
        if guard.project.is_some()
            || !matches!(writer.skill_rules, Some(SkillRules::GuardedNames { .. }))
            || link.project.is_some()
            || link.library
            || !matches!(link.format, Format::SkillHome)
            || !link.owners.iter().any(|id| !self.providers.is_removed(id))
            || !guard.readers.iter().any(|id| {
                !self.providers.is_removed(id)
                    && link.readers.contains(id)
                    && !link.owners.contains(id)
            })
        {
            return Err(STALE.into());
        }

        let mut remaining = MAX_ROWS;
        for source in list.files.values() {
            if !matches!(source.format, Format::SkillHome | Format::SkillDirectory) {
                continue;
            }
            if Instant::now() >= deadline {
                return Err(INCOMPLETE.into());
            }
            let affected = source.readers.iter().any(|id| guard.readers.contains(id));
            if source
                .conflicts_with_guard(name, origin, affected, deadline, &mut remaining)
                .map_err(|_| INCOMPLETE)?
            {
                return Err(if releasing {
                    "Another Skill or link may still need the OpenCode permission. It was kept."
                } else {
                    "Another Skill or link could be affected. Review access in OpenCode first."
                }
                .into());
            }
        }
        if Instant::now() >= deadline {
            return Err(INCOMPLETE.into());
        }
        Ok(())
    }
}

impl Source {
    fn conflicts_with_guard(
        &self,
        name: &str,
        origin: &str,
        affected: bool,
        deadline: Instant,
        remaining: &mut usize,
    ) -> Result<bool, Error> {
        // An optional, never-created profile root is ordinary. A missing Project
        // may be offline, so it cannot establish the absence of a namesake.
        if self.project.is_none()
            && !self.library
            && !self.root.try_exists().map_err(|_| Error::Io)?
        {
            return Ok(false);
        }
        let root = OpenWorkspace::open(&self.root)?;
        let path = Path::new(self.relative);
        let directory = match root.entry(path, true) {
            Ok(entry) => entry,
            Err(Error::Missing) if !self.library => return Ok(false),
            Err(error) => return Err(error),
        };
        let home = self.root.join(path);
        if directory.has_child(name)? {
            // A library copy or another harness's link to this same Skill is
            // harmless only when the guarded profile cannot read that location.
            if affected
                || skill_id(&path_spelling::canonical(home.join(name)).map_err(|_| Error::Io)?)
                    != origin
            {
                return Ok(true);
            }
        }
        let mut conflict = false;
        if affected {
            // The listing intentionally tolerates broken links. For permission
            // changes only a definitely dangling, differently named alias is safe.
            let mut seen = 0;
            directory.walk_directory_entries(deadline, |item| {
                seen += 1;
                if seen > 1000 || *remaining == 0 {
                    return Err(Error::Limit);
                }
                *remaining -= 1;
                if conflict {
                    return Ok(());
                }
                let (alias, kind) = item.ok_or(Error::Restricted)?;
                if !matches!(
                    kind,
                    WorkspaceDirectoryEntryKind::Directory | WorkspaceDirectoryEntryKind::Symlink
                ) {
                    return Ok(());
                }
                match path_spelling::canonical(home.join(alias)) {
                    Ok(folder) => conflict = skill_id(&folder) == origin,
                    Err(e)
                        if kind == WorkspaceDirectoryEntryKind::Symlink
                            && alias != name
                            && e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return Err(Error::Io),
                }
                Ok(())
            })?;
        }
        root.verify_entry(path, true, &directory)?;
        Ok(conflict)
    }
}
