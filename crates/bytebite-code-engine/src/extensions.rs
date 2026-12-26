//! A local inventory, requested only while viewing Extensions. No provider
//! process, network, shell or project code. All I/O runs off the engine lock.
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod edit;
mod marketplace;

static WRITING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

use super::{Engine, provider_registry::ProviderRegistry};
use bytebite_code_checkpoint::workspace_tree::{OpenWorkspace, WorkspaceEntryError as Error};
use bytebite_code_contracts::{
    ExtensionChange, ExtensionFile, ExtensionInventory, ExtensionKind, LocalExtension,
    PluginComparison, Project, SkillFile, WorkspaceDirectoryEntryKind,
};
use bytebite_code_provider::{
    agent_endpoint::AGENT_SERVER,
    extensions::{ExtensionSource, Format, Location, WriterKind},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const CAN_EDIT: bool = cfg!(any(target_os = "macos", target_os = "linux"));
const STALE: &str =
    "The file, project or profile changed. Refresh Extensions and review the new settings.";
const LIMIT: u64 = 1024 * 1024;
const MAX_ROWS: usize = 4000;
const MAX_SOURCES: usize = 1024;

struct Source {
    root: PathBuf,
    relative: &'static str,
    project: Option<String>,
    readers: Vec<String>,
    format: Format,
    ambiguous: bool,
    alternatives: Vec<&'static str>,
}

struct Inventory {
    providers: ProviderRegistry,
    projects: Vec<Project>,
}

impl Engine {
    fn extension_context(&self) -> Result<Inventory, String> {
        let state = self.0.lock_state()?;
        if state.store.is_none() {
            return Err("Local extension settings are unavailable.".into());
        }
        Ok(Inventory {
            providers: state.providers.clone(),
            projects: state.ordered_projects(),
        })
    }

    pub fn extension_inventory(&self) -> Result<ExtensionInventory, String> {
        let context = self.extension_context()?;
        let deadline = Instant::now() + Duration::from_secs(4);
        let (sources, partial) = context.sources(deadline);
        let mut result = ExtensionInventory {
            files: Vec::new(),
            comparisons: Vec::new(),
            markets: context
                .providers
                .instance_ids()
                .into_iter()
                .filter_map(|id| context.market(&id))
                .collect(),
            partial,
        };
        let mut rows = 0;
        let mut budget = 16 * LIMIT;
        let mut markets = Vec::new();
        for (id, source) in sources {
            if matches!(source.format, Format::Marketplace(_)) {
                markets.push(source);
                continue;
            }
            if Instant::now() >= deadline || rows >= MAX_ROWS || budget == 0 {
                result.partial = true;
                break;
            }
            match source.inspect(id, deadline, &mut budget) {
                Ok(Some(mut file)) => {
                    file.entries.retain(|row| {
                        row.name != AGENT_SERVER
                            && !row.name.trim().is_empty()
                            && row.name.len() <= 256
                            && row
                                .version
                                .as_ref()
                                .is_none_or(|v| v.len() <= 128 && !v.chars().any(char::is_control))
                            && !row.name.chars().any(char::is_control)
                    });
                    if rows + file.entries.len() > MAX_ROWS {
                        result.partial = true;
                        file.entries.truncate(MAX_ROWS - rows);
                    }
                    rows += file.entries.len();
                    if partial {
                        file.writer = None;
                    }
                    if !file.entries.is_empty() || file.writer.is_some() {
                        result.files.push(file)
                    }
                }
                Ok(None) | Err(Error::Missing) => (),
                Err(_) => result.partial = true,
            }
        }
        let mut remaining = 128;
        for market in markets {
            if Instant::now() >= deadline || remaining == 0 || budget == 0 {
                result.partial = true;
                break;
            }
            if let Err(err) =
                market.compare_plugins(&context, &mut result, &mut remaining, &mut budget, deadline)
            {
                if !matches!(err, Error::Missing) {
                    result.partial = true
                }
            }
        }
        Ok(result)
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub fn change_extension(&self, change: ExtensionChange) -> Result<(), String> {
        let _writer = WRITING
            .try_lock()
            .map_err(|_| "Another extension change is in progress.")?;
        let context = self.extension_context()?;
        let (mut sources, incomplete) = context.sources(Instant::now() + Duration::from_secs(4));
        if incomplete {
            return Err(STALE.into());
        }
        let source = sources
            .remove(&change.id)
            .filter(|source| !source.ambiguous)
            .ok_or(STALE)?;
        // A fresh native key prevents an undiscovered config layer from
        // contributing credentials or a command to a new endpoint.
        let mut change = change;
        if let bytebite_code_contracts::ExtensionEdit::AddServer { name, .. } = &mut change.edit {
            if name.len() > 40
                || name.is_empty()
                || name.eq_ignore_ascii_case(AGENT_SERVER)
                || name.eq_ignore_ascii_case("codex_apps")
                || name.contains("--bb-")
            {
                return Err("Use a server name of 1 to 40 characters.".into());
            }
            let label = name.clone();
            source.check_server_key(&sources, &label, true)?;
            name.push_str(&format!(
                "--bb-{}",
                &uuid::Uuid::new_v4().simple().to_string()[..16]
            ));
        }
        let skill_path = source.assignment(&change.edit, &sources)?;
        let storage = self
            .0
            .lock_state()?
            .store
            .as_ref()
            .and_then(|store| store.path.parent())
            .map(Path::to_owned)
            .ok_or(STALE)?;
        if !storage.is_absolute()
            || context
                .projects
                .iter()
                .any(|p| storage.starts_with(&p.root))
        {
            return Err("Choose an application data folder outside your projects before editing native settings.".into());
        }
        source.apply(&change, skill_path.as_deref(), &storage, || {
            if source.assignment(&change.edit, &sources)? != skill_path {
                return Err(STALE.into());
            }
            if let bytebite_code_contracts::ExtensionEdit::SetEnabled {
                extension: ExtensionKind::McpServer,
                name,
                enabled: true,
            } = &change.edit
            {
                source.check_server_key(&sources, name, false)?;
            }
            let state = self.0.lock_state()?;
            if state.ordered_projects() != context.projects
                || state.providers.instance_ids() != context.providers.instance_ids()
                || source.readers.iter().any(|id| {
                    state.providers.binding_revision(id) != context.providers.binding_revision(id)
                })
            {
                return Err(STALE.into());
            }
            Ok(())
        })?;
        let mut state = self.0.lock_state()?;
        for instance in source.readers {
            self.forget_command_catalogs(&mut state, &instance);
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn change_extension(&self, _: ExtensionChange) -> Result<(), String> {
        Err("Editing native configuration is unavailable on this platform.".into())
    }
}

impl Inventory {
    fn sources(&self, deadline: Instant) -> (BTreeMap<String, Source>, bool) {
        let mut sources = BTreeMap::<String, Source>::new();
        let user = std::env::home_dir();
        let mut partial = false;
        let mut visited = 0;
        for instance in self.providers.instance_ids() {
            if Instant::now() >= deadline {
                return (sources, true);
            }
            let Some(adapter) = self.providers.get(&instance) else {
                partial = true;
                continue;
            };
            let profile = adapter.extension_home();
            if profile.is_none()
                && adapter
                    .extension_sources()
                    .iter()
                    .any(|entry| matches!(entry.2, Format::Config(_, Some(_))))
            {
                partial = true;
            }
            for &ExtensionSource(location, relative, format) in adapter.extension_sources() {
                // A server configuration can have alternative formats in one scope.
                // Offer the adapter's first path only when neither format exists.
                let variants: Vec<_> = adapter
                    .extension_sources()
                    .iter()
                    .filter_map(|entry| match (entry.2, format) {
                        (Format::Config(_, Some(a)), Format::Config(_, Some(b)))
                            if entry.0 == location
                                && a.kind == WriterKind::Servers
                                && b.kind == a.kind =>
                        {
                            Some(entry.1)
                        }
                        _ => None,
                    })
                    .collect();
                let mut add = |root: &Path, project: Option<String>| {
                    if !root.is_absolute() {
                        partial = true;
                        return;
                    }
                    let path = root.join(relative);
                    let alternatives = variants
                        .iter()
                        .copied()
                        .filter(|s| *s != relative)
                        .collect::<Vec<_>>();
                    let mut format = format;
                    if !alternatives.is_empty() {
                        let present = |name: &str| match root.join(name).symlink_metadata() {
                            Ok(_) => true,
                            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
                        };
                        let conflict = alternatives.iter().any(|s| present(s));
                        if !present(relative) && (conflict || variants.first() != Some(&relative)) {
                            return;
                        }
                        if conflict && let Format::Config(read, _) = format {
                            format = Format::Config(read, None);
                        }
                    }
                    let id = format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()));
                    let source = sources.entry(id).or_insert_with(|| Source {
                        root: root.to_owned(),
                        relative,
                        project: project.clone(),
                        readers: Vec::new(),
                        ambiguous: false,
                        alternatives,
                        format,
                    });
                    let shared_skill = matches!(
                        (source.format, format),
                        (Format::SkillDirectory, Format::SkillDirectory)
                    );
                    if source.project != project || (source.relative != relative && !shared_skill) {
                        source.ambiguous = true;
                        // The same physical target has two different scope interpretations.
                        partial = true;
                    } else if !source.readers.contains(&instance) {
                        source.readers.push(instance.clone())
                    }
                };
                match location {
                    Location::Project => {
                        for project in &self.projects {
                            visited += 1;
                            if visited > MAX_SOURCES {
                                return (sources, true);
                            }
                            add(Path::new(&project.root), Some(project.id.clone()));
                        }
                    }
                    Location::Profile => {
                        if let Some(dir) = &profile {
                            add(dir, None)
                        }
                    }
                    Location::User => {
                        if let Some(dir) = &user {
                            add(dir, None)
                        }
                    }
                }
                if sources.len() >= MAX_SOURCES {
                    return (sources, true);
                }
            }
        }
        (sources, partial)
    }
}

impl Source {
    fn inspect(
        &self,
        id: String,
        deadline: Instant,
        budget: &mut u64,
    ) -> Result<Option<ExtensionFile>, Error> {
        if self.ambiguous {
            return Err(Error::Restricted);
        }
        if !self.root.try_exists().map_err(|_| Error::Io)? {
            return Ok(None);
        }
        let root = OpenWorkspace::open(&self.root)?;
        let path = Path::new(self.relative);
        let mut skill_rules = BTreeMap::new();
        let (entries, revision, writer) = match self.format {
            Format::Config(read, edit) => {
                let text = match self.read_text(&root, budget) {
                    Ok(text) => Some(text),
                    Err(Error::Missing) if edit.is_some() => None,
                    Err(err) => return Err(err),
                };
                let rows = read(text.as_deref().unwrap_or_default()).ok_or(Error::Io)?;
                if let Some(writer) = edit.filter(|_| self.project.is_none()) {
                    if let Some(rules) = writer
                        .skill_rules
                        .and_then(|read| read(text.as_deref().unwrap_or_default()))
                    {
                        if rules.len() > MAX_ROWS {
                            return Err(Error::Limit);
                        }
                        for (path, enabled) in rules {
                            skill_rules.insert(skill_id(&path), enabled);
                        }
                    }
                }
                let revision = self.revision(&root, text.as_deref())?;
                (rows, revision, edit.filter(|_| CAN_EDIT).map(|w| w.kind))
            }
            Format::Marketplace(_) => return Ok(None),
            Format::SkillDirectory => {
                let directory = root.entry(path, true)?;
                let mut entries = Vec::new();
                let mut seen = 0;
                directory.walk_directory_entries(deadline, |item| {
                    seen += 1;
                    if seen > 1000 {
                        return Err(Error::Limit);
                    }
                    let Some((name, WorkspaceDirectoryEntryKind::Directory)) = item else {
                        return Ok(());
                    };
                    let file = path.join(name).join("SKILL.md");
                    match root.entry(&file, false) {
                        Ok(entry) => {
                            root.verify_entry(&file, false, &entry)?;
                            entries.push(LocalExtension {
                                kind: ExtensionKind::Skill,
                                service: None,
                                skill: Some(SkillFile {
                                    id: skill_id(&self.root.join(&file)),
                                    revision: skill_revision(&root, &entry.revision)?,
                                }),
                                name: name.to_owned(),
                                version: None,
                                enabled: None,
                            });
                        }
                        Err(Error::Missing | Error::Symlink) => (),
                        Err(err) => return Err(err),
                    }
                    Ok(())
                })?;
                root.verify_entry(path, true, &directory)?;
                (entries, String::new(), None)
            }
        };
        root.verify()?;
        Ok(Some(ExtensionFile {
            id,
            instances: self.readers.clone(),
            project_id: self.project.clone(),
            source: self.relative.into(),
            revision,
            writer,
            skill_rules,
            entries,
        }))
    }

    fn read_text(&self, root: &OpenWorkspace, budget: &mut u64) -> Result<String, Error> {
        Self::read_file(root, Path::new(self.relative), budget)
    }

    fn compare_plugins(
        &self,
        context: &Inventory,
        inventory: &mut ExtensionInventory,
        remaining: &mut usize,
        budget: &mut u64,
        deadline: Instant,
    ) -> Result<(), Error> {
        let Format::Marketplace(offers) = self.format else {
            return Ok(());
        };
        if self.ambiguous {
            return Err(Error::Restricted);
        }
        let root = OpenWorkspace::open(&self.root)?;
        let catalog = self.read_text(&root, budget)?;
        let offers = offers(&catalog).ok_or(Error::Io)?;
        for id in &self.readers {
            let Some(home) = context.providers.get(id).and_then(|p| p.extension_home()) else {
                continue;
            };
            if !home.try_exists().map_err(|_| Error::Io)? {
                continue;
            }
            let profile = OpenWorkspace::open(&home)?;
            for offer in &offers {
                if *remaining == 0 || Instant::now() >= deadline {
                    return Err(Error::Limit);
                }
                *remaining -= 1;
                let cached = match Self::read_file(&profile, &offer.cached, budget) {
                    Ok(text) => text,
                    Err(Error::Missing) => continue,
                    Err(_) => {
                        inventory.partial = true;
                        continue;
                    }
                };
                let Some((cached, offered, newer)) = Self::read_file(&root, &offer.offered, budget)
                    .ok()
                    .and_then(|local| (offer.compare)(&offer.name, &cached, &local))
                else {
                    inventory.partial = true;
                    continue;
                };
                inventory.comparisons.push(PluginComparison {
                    instance: id.clone(),
                    project_id: self.project.clone(),
                    name: offer.name.clone(),
                    cached,
                    offered,
                    newer,
                })
            }
            profile.verify()?;
        }
        root.verify()
    }

    fn read_file(root: &OpenWorkspace, path: &Path, budget: &mut u64) -> Result<String, Error> {
        let file = root.entry(path, false)?;
        if file.size > LIMIT || file.size > *budget {
            return Err(Error::Limit);
        }
        *budget -= file.size;
        let mut text = String::new();
        (&file.file)
            .take(file.size + 1)
            .read_to_string(&mut text)
            .map_err(|_| Error::Io)?;
        if text.len() as u64 != file.size {
            return Err(Error::Changed);
        }
        root.verify_entry(path, false, &file)?;
        Ok(text)
    }

    fn revision(&self, root: &OpenWorkspace, text: Option<&str>) -> Result<String, Error> {
        for other in &self.alternatives {
            if matches!(self.format, Format::Config(_, Some(_)))
                && !matches!(root.entry(Path::new(other), false), Err(Error::Missing))
            {
                return Err(Error::Changed);
            }
        }
        let mut digest = Sha256::new();
        digest.update(format!(
            "{:?}|{:?}|{:?}|{}",
            root.identity()?,
            self.project,
            self.readers,
            text.is_some()
        ));
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            use std::os::unix::fs::MetadataExt;
            let parent = Path::new(self.relative).parent().ok_or(Error::Io)?;
            match root.entry(parent, true) {
                Ok(dir) => {
                    let meta = dir.file.metadata().map_err(|_| Error::Io)?;
                    digest.update(meta.dev().to_le_bytes());
                    digest.update(meta.ino().to_le_bytes());
                }
                Err(Error::Missing) if text.is_none() => (),
                Err(error) => return Err(error),
            }
        }
        if text.is_some() {
            let entry = root.entry(Path::new(self.relative), false)?;
            digest.update(format!("{:?}", entry.revision));
        }
        digest.update(text.unwrap_or_default());
        Ok(format!("{:x}", digest.finalize()))
    }
}

fn skill_id(path: &Path) -> String {
    format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()))
}

fn skill_revision(
    root: &OpenWorkspace,
    revision: &bytebite_code_checkpoint::workspace_tree::EntryRevision,
) -> Result<String, Error> {
    Ok(format!(
        "{:x}",
        Sha256::digest(format!("{:?}|{:?}", root.identity()?, revision))
    ))
}
