//! One Skill folder, linked into the harnesses that use it. Linking never moves,
//! copies or deletes the Skill. Only the app's own library copy can be removed.
use super::*;
use bytebite_code_checkpoint::folder_link;
use bytebite_code_contracts::ExtensionEdit;

pub(super) const UNCHECKED: &str = "Could not check every Skill folder, so nothing was removed.";
const ADD: &str = "Could not add this Skill. Check the app data folder.";

/// A name every platform can store, so a copy never differs from its source.
fn plain_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|port| {
        stem.strip_prefix(port)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    });
    !device
        && !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
}

impl Engine {
    /// Add downloaded files to the app's Skill library. No harness uses them yet.
    /// Returns the identity the inventory gives this Skill.
    pub fn add_skill_files(&self, name: &str, files: &[NewSkillFile]) -> Result<String, String> {
        if !files.iter().any(|file| file.path == "SKILL.md")
            || files.iter().any(|file| {
                file.path.split('/').any(|part| {
                    // A hidden file is ordinary content. A path out of the folder is not.
                    !plain_name(part.strip_prefix('.').unwrap_or(part))
                        || part.eq_ignore_ascii_case(".git")
                })
            })
        {
            return Err("This Skill has files that cannot be added.".into());
        }
        self.add_to_library(name, |library, place| {
            let staged = library.join(format!(".adding-{}", uuid::Uuid::new_v4()));
            let write = || -> std::io::Result<()> {
                for file in files {
                    let path = staged.join(&file.path);
                    std::fs::create_dir_all(path.parent().unwrap_or(&staged))?;
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&path)
                        .and_then(|mut out| std::io::Write::write_all(&mut out, &file.bytes))?;
                    #[cfg(unix)]
                    if file.executable {
                        use std::os::unix::fs::PermissionsExt;
                        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
                    }
                }
                std::fs::rename(&staged, place)
            };
            let written = write();
            if written.is_err() {
                let _ = std::fs::remove_dir_all(&staged);
            }
            written
        })
    }

    /// Add a folder the user chose. It stays where it is and the library links to it.
    pub fn add_skill_folder(&self, folder: &Path) -> Result<String, String> {
        let folder = path_spelling::canonical(folder).map_err(|_| "This folder is unavailable.")?;
        if !folder.join("SKILL.md").is_file() {
            return Err("Choose a folder that contains a SKILL.md file.".into());
        }
        let name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("Choose a folder with a plain name.")?
            .to_owned();
        self.add_to_library(&name, |_, place| folder_link::create(place, &folder))
    }

    fn add_to_library(
        &self,
        name: &str,
        add: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<String, String> {
        if !plain_name(name) {
            return Err("This Skill's folder name cannot be used.".into());
        }
        let _writer = WRITING.try_lock().map_err(|_| BUSY)?;
        let data = self.extension_context()?.data.ok_or(ADD)?;
        let library = data.join("skills");
        match std::fs::create_dir(&library) {
            Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(ADD.into());
            }
            _ => (),
        }
        OpenWorkspace::open(&data)
            .and_then(|root| root.entry(Path::new("skills"), true))
            .map_err(|_| ADD)?;
        let place = library.join(name);
        if let Ok(entry) = place.symlink_metadata() {
            // The chosen folder behind this link is gone, so the name is free again.
            let broken = entry.file_type().is_symlink()
                && place
                    .metadata()
                    .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
            if broken {
                folder_link::remove(&place).map_err(|_| ADD)?;
            }
        }
        if place.symlink_metadata().is_ok() {
            return Err(format!("The library already has a Skill named {name}."));
        }
        add(&library, &place).map_err(|_| ADD)?;
        path_spelling::canonical(&place)
            .map(|folder| skill_id(&folder))
            .map_err(|_| ADD.into())
    }
}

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
            ExtensionEdit::RemoveSkill { name, revision } => {
                let skill = self.reviewed_skill(name, revision)?;
                if !self.library {
                    return Err(STALE.into());
                }
                let deadline = Instant::now() + Duration::from_secs(4);
                for (id, source) in sources {
                    // Harness links name the Skill's own folder, so only deleting a copy breaks them.
                    if skill.file.linked
                        || source.library
                        || !matches!(source.format, Format::SkillHome | Format::SkillDirectory)
                    {
                        continue;
                    }
                    let used = match source.inspect(id.clone(), deadline, &mut { LIMIT }) {
                        Ok(Some(file)) => file.entries.iter().any(|entry| {
                            entry
                                .skill
                                .as_ref()
                                .is_some_and(|used| used.origin == skill.file.origin)
                        }),
                        Ok(None) | Err(Error::Missing) => false,
                        Err(_) => {
                            return Err(UNCHECKED.into());
                        }
                    };
                    if used {
                        return Err("Turn this Skill off in every harness first.".into());
                    }
                }
                let place = home.join(name);
                if skill.file.linked {
                    folder_link::remove(&place)
                } else {
                    std::fs::remove_dir_all(&place)
                }
                .map_err(|_| "Could not remove this Skill. Check the folder permissions.")?;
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
