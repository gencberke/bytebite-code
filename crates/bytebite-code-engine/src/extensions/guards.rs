//! OpenCode also reads Claude's Skill home. A protective deny belongs to
//! ByteBite only after a verified write. A missing receipt never grants removal.
use super::*;
use bytebite_code_contracts::ExtensionEdit;
use rusqlite::params;

const RETAINED: &str =
    "The link was removed. Check the OpenCode permission before changing access again.";
const RECORD: &str =
    "Could not confirm ownership of the OpenCode permission. Review it before retrying.";

pub(super) struct Protection<'a> {
    name: &'a str,
    destination: &'a str,
    origin: &'a str,
    adding: bool,
}

impl Engine {
    /// The native review names the shared home and every configuration it
    /// may touch. Hold the same gate as explicit edits across the whole order.
    pub fn change_skill_access(
        &self,
        mut changes: Vec<ExtensionChange>,
        guards: Vec<(String, String)>,
    ) -> Result<Option<String>, String> {
        let _writer = WRITING.try_lock().map_err(|_| BUSY)?;
        let change = changes.pop().ok_or(STALE)?;
        let (name, directory, revision, adding) = match &change.edit {
            ExtensionEdit::LinkSkill {
                directory,
                name,
                revision,
            } => (name, directory, revision, true),
            ExtensionEdit::UnlinkSkill { name, revision } => (name, &change.id, revision, false),
            _ => return Err(STALE.into()),
        };
        if change.proposal.is_some() || guards.is_empty() || guards.len() > MAX_SOURCES {
            return Err(STALE.into());
        }
        let context = self.extension_context()?;
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut list = Sources::default();
        if !context.collect(&mut list, deadline, Scope::Configs)
            || !context.collect(&mut list, deadline, Scope::Discovery)
        {
            return Err(STALE.into());
        }
        let home = list.files.get(&change.id).ok_or(STALE)?;
        let skill = list
            .files
            .get(directory)
            .ok_or(STALE)?
            .reviewed_skill(name, revision)?;
        let protection = Protection {
            name,
            destination: &change.id,
            origin: &skill.file.origin,
            adding,
        };
        for earlier in &changes {
            let valid = match &earlier.edit {
                ExtensionEdit::UnlinkSkill { name: other, .. } => !adding && other == name,
                ExtensionEdit::SkillRule { name: other, .. } => adding && other == name,
                _ => false,
            };
            if !valid
                || earlier.proposal.is_some()
                || guards.iter().any(|(id, _)| id == &earlier.id)
            {
                return Err(STALE.into());
            }
        }
        let protect = |(id, revision): &(String, String)| {
            let config = list.files.get(id).ok_or(STALE)?;
            let reviewed = ExtensionChange {
                id: id.clone(),
                revision: revision.clone(),
                edit: change.edit.clone(),
                proposal: None,
            };
            self.protect_skill(&context, config, &reviewed, &protection)
        };
        let mut protected = Vec::new();
        if adding {
            for guard in &guards {
                let config = list.files.get(&guard.0).ok_or(STALE)?;
                check_project_permissions(config, &list.files, name)?;
                let revision = protect(guard)?.unwrap_or_else(|| guard.1.clone());
                protected.push((guard.0.as_str(), revision));
            }
        }
        // A failed prerequisite never exposes the Skill. A retained deny is
        // safer than rolling back over an independent user edit.
        for prerequisite in changes {
            self.write_extension(prerequisite)?;
        }
        self.check_extension_binding(&context, home)?;
        self.write_with_guards(change.clone(), &protected)?;
        if !adding {
            let mut retained = false;
            for guard in &guards {
                if protect(guard).is_err() {
                    retained = true;
                }
            }
            if retained {
                return Ok(Some(RETAINED.into()));
            }
        }
        Ok(None)
    }

    fn protect_skill(
        &self,
        context: &Inventory,
        config: &Source,
        change: &ExtensionChange,
        protection: &Protection<'_>,
    ) -> Result<Option<String>, String> {
        let Protection {
            name,
            destination,
            origin,
            adding,
        } = *protection;
        if config.ambiguous || config.project.is_some() {
            return Err(STALE.into());
        }
        if !adding {
            let state = self.0.lock_state()?;
            let db = &state.store.as_ref().ok_or(STALE)?.connection;
            let owned: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM extension_skill_guards
                 WHERE config=?1 AND name=?2 AND destination=?3 AND origin=?4 AND revision=?5)",
                    params![change.id, name, destination, origin, change.revision],
                    |row| row.get(0),
                )
                .map_err(|_| RECORD)?;
            if !owned {
                return Err(RETAINED.into());
            }
        }
        let revision = config.apply(
            change,
            context.extension_storage()?,
            || {
                self.check_extension_binding(context, config)?;
                // An existing user deny needs no edit and never enters
                // publication. Namesakes only matter for a new or removed rule.
                context.check_skill_visibility(&change.id, destination, name, origin, !adding)
            },
            |writer, text| {
                let Some(SkillRules::GuardedNames { guard, .. }) = writer.skill_rules else {
                    return Err(STALE);
                };
                guard(text, name, adding)
            },
        )?;
        if let Some(revision) = &revision {
            self.advance_skill_guards(change, revision, Some(protection))?;
            let mut state = self.0.lock_state()?;
            for reader in &config.readers {
                self.forget_command_catalogs(&mut state, reader);
            }
        }
        Ok(revision)
    }

    // Only an uninterrupted chain of verified ByteBite edits can advance
    // another Skill's receipt. An explicit permission decision retires it.
    pub(super) fn advance_skill_guards(
        &self,
        change: &ExtensionChange,
        revision: &str,
        guard: Option<&Protection<'_>>,
    ) -> Result<(), String> {
        let mut state = self.0.lock_state()?;
        let db = &mut state.store.as_mut().ok_or(STALE)?.connection;
        let tx = db.transaction().map_err(|_| RECORD)?;
        let name = match (&change.edit, guard) {
            (_, Some(protection)) => Some(protection.name),
            (ExtensionEdit::SkillRule { name, .. }, _) => Some(name.as_str()),
            _ => None,
        };
        tx.execute(
            "DELETE FROM extension_skill_guards WHERE config=?1 AND (revision<>?2 OR name=?3)",
            params![change.id, change.revision, name],
        )
        .map_err(|_| RECORD)?;
        tx.execute(
            "UPDATE extension_skill_guards SET revision=?1 WHERE config=?2 AND revision=?3",
            params![revision, change.id, change.revision],
        )
        .map_err(|_| RECORD)?;
        if let Some(p) = guard.filter(|p| p.adding) {
            tx.execute(
                "INSERT INTO extension_skill_guards(config,name,destination,origin,revision)
                        VALUES(?1,?2,?3,?4,?5)",
                params![change.id, p.name, p.destination, p.origin, revision],
            )
            .map_err(|_| RECORD)?;
        }
        tx.commit().map_err(|_| RECORD)?;
        Ok(())
    }
}

impl Inventory {
    // A reader already using the Skill needs no new permission. Its last
    // route may have disappeared between showing the review and Confirm.
    pub(super) fn check_link_readers(
        &self,
        home: &Source,
        sources: &BTreeMap<String, Source>,
        edit: &ExtensionEdit,
        available: &[String],
        protected: &[(&str, String)],
    ) -> Result<(), String> {
        let ExtensionEdit::LinkSkill {
            directory,
            name,
            revision,
        } = edit
        else {
            return Err(STALE.into());
        };
        if !home.owners.iter().any(|id| available.contains(id)) {
            return Err(STALE.into());
        }
        for reader in home.readers.iter().filter(|id| !home.owners.contains(id)) {
            let provider = self.providers.get(reader).ok_or(STALE)?;
            if !provider.extension_sources().iter().any(|entry| {
                matches!(
                    entry.2,
                    Format::Config(
                        _,
                        Some(ConfigWriter {
                            skill_rules: Some(SkillRules::GuardedNames { .. }),
                            ..
                        })
                    )
                )
            }) {
                continue;
            }
            if !available.contains(reader) {
                return Err("OpenCode can still read this folder. Add it back to review its access before linking.".into());
            }
            if let Some((config, expected)) = protected.iter().find_map(|(id, expected)| {
                let file = sources.get(*id)?;
                file.readers.contains(reader).then_some((file, expected))
            }) {
                if config.ambiguous || config.project.is_some() {
                    return Err(STALE.into());
                }
                let root = OpenWorkspace::open(&config.root).map_err(|_| STALE)?;
                let text = config.read_text(&root, &mut { LIMIT }).map_err(|_| STALE)?;
                if config.revision(&root, Some(&text)).map_err(|_| STALE)? != *expected {
                    return Err(STALE.into());
                }
                check_project_permissions(config, sources, name)?;
                continue;
            }
            let skill = sources
                .get(directory)
                .ok_or(STALE)?
                .reviewed_skill(name, revision)?;
            let visible = sources.values().any(|s| {
                s.project.is_none()
                    && s.readers.contains(reader)
                    && s.reviewed_skill(name, revision)
                        .is_ok_and(|other| other.file.origin == skill.file.origin)
            });
            if !visible {
                return Err(
                    "OpenCode access changed. Refresh Extensions and review the Skill again."
                        .into(),
                );
            }
        }
        Ok(())
    }
}

// Never assume a global deny overrides a conflicting Project permission.
// The per-format validator checks overrides without publishing its proposed edit.
fn check_project_permissions(
    config: &Source,
    sources: &BTreeMap<String, Source>,
    name: &str,
) -> Result<(), String> {
    const CONFLICT: &str = "Check OpenCode permissions in your Projects before linking this Skill.";
    let mut remaining = 4 * LIMIT;
    for project in sources.values().filter(|s| {
        s.project.is_some()
            && matches!(s.format, Format::Config(..))
            && s.readers.iter().any(|id| config.readers.contains(id))
    }) {
        let root = OpenWorkspace::open(&project.root).map_err(|_| CONFLICT)?;
        let text = match project.read_text(&root, &mut remaining) {
            Ok(text) => text,
            Err(Error::Missing) => continue,
            Err(_) => return Err(CONFLICT.into()),
        };
        let Format::Config(
            _,
            Some(ConfigWriter {
                skill_rules: Some(SkillRules::GuardedNames { guard, .. }),
                ..
            }),
        ) = project.format
        else {
            return Err(CONFLICT.into());
        };
        guard(&text, name, true).map_err(|_| CONFLICT)?;
    }
    Ok(())
}
