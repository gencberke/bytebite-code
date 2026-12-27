//! One Skill folder, linked into the harnesses that use it. The Skill itself is
//! never moved, copied or deleted here.
use super::*;
use bytebite_code_checkpoint::folder_link;
use bytebite_code_contracts::ExtensionEdit;

impl Source {
    /// The Skill the user reviewed, still at the same place and unchanged.
    pub(super) fn reviewed_skill(&self, name: &str, revision: &str) -> Result<Skill, String> {
        let mut parts = Path::new(name).components();
        if self.ambiguous
            || !matches!(self.format, Format::SkillDirectory | Format::SkillHome)
            || !matches!(parts.next(), Some(std::path::Component::Normal(part)) if part == name)
            || parts.next().is_some()
            || name.len() > 256
            || name.chars().any(char::is_control)
        {
            return Err(STALE.into());
        }
        let root = OpenWorkspace::open(&self.root).map_err(|_| STALE)?;
        root.entry(Path::new(self.relative), true)
            .map_err(|_| STALE)?;
        let linked = self
            .root
            .join(self.relative)
            .join(name)
            .symlink_metadata()
            .map_err(|_| STALE)?
            .file_type()
            .is_symlink();
        self.skill(&root, name, linked)
            .ok()
            .filter(|skill| skill.file.revision == revision)
            .ok_or_else(|| STALE.into())
    }

    /// Add or remove a link in this harness's own folder. False for other edits.
    pub(super) fn change_links(
        &self,
        edit: &ExtensionEdit,
        sources: &BTreeMap<String, Source>,
    ) -> Result<bool, String> {
        let home = self.root.join(self.relative);
        match edit {
            ExtensionEdit::LinkSkill {
                directory,
                name,
                revision,
            } => {
                let origin = sources
                    .get(directory)
                    .filter(|origin| origin.project.is_none())
                    .ok_or(STALE)?;
                let skill = origin.reviewed_skill(name, revision)?;
                self.check_skill_home()?;
                let root = OpenWorkspace::open(&self.root).map_err(|_| STALE)?;
                match root.entry(Path::new(self.relative), true) {
                    Ok(_) => (),
                    Err(Error::Missing) if self.skill_home_can_be_created(&root) => {
                        std::fs::create_dir(&home)
                            .map_err(|_| "Could not create this harness's Skill folder.")?;
                    }
                    Err(_) => return Err(STALE.into()),
                }
                folder_link::create(&home.join(name), &skill.folder).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::AlreadyExists {
                        format!(
                            "This harness already has something named {name} in its Skill folder."
                        )
                    } else {
                        "Could not link this Skill. Check the folder permissions.".to_owned()
                    }
                })?;
                Ok(true)
            }
            ExtensionEdit::UnlinkSkill { name, revision } => {
                self.check_skill_home()?;
                if !self.reviewed_skill(name, revision)?.file.linked {
                    return Err(
                        "This harness stores the Skill itself, so it was left in place.".into(),
                    );
                }
                folder_link::remove(&home.join(name))
                    .map_err(|_| "Could not remove the link. Check the folder permissions.")?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn check_skill_home(&self) -> Result<(), String> {
        (matches!(self.format, Format::SkillHome) && self.project.is_none())
            .then_some(())
            .ok_or_else(|| STALE.into())
    }
}
