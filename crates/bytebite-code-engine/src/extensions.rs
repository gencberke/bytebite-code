//! A local inventory, requested only while viewing Extensions. No provider
//! process, network, shell or project code. All I/O runs off the engine lock.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod edit;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod guards;
mod marketplace;
pub(crate) mod proposals;
pub(crate) mod servers;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod skills;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod visibility;

/// One downloaded file, relative to its Skill folder.
pub struct NewSkillFile {
    pub path: String,
    pub bytes: Vec<u8>,
    pub executable: bool,
}

static WRITING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

use super::{Engine, provider_registry::ProviderRegistry};
use bytebite_code_checkpoint::workspace_tree::{OpenWorkspace, WorkspaceEntryError as Error};
use bytebite_code_contracts::{
    ExtensionChange, ExtensionFile, ExtensionInventory, ExtensionKind, LocalExtension,
    PluginComparison, Project, SkillFile, WorkspaceDirectoryEntryKind, path_spelling,
};
use bytebite_code_provider::{
    agent_endpoint::AGENT_SERVER,
    extensions::{
        ConfigWriter, ExtensionSource, Format, Location, ServerChange, SkillRules, WriterKind,
    },
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const CAN_EDIT: bool = cfg!(any(target_os = "macos", target_os = "linux", windows));
const BUSY: &str = "Another extension change is in progress.";
const STALE: &str =
    "The file, project or profile changed. Refresh Extensions and review the new settings.";
const LIMIT: u64 = 1024 * 1024;
/// A harness keeps its own state beside the servers in the file it rewrites.
const HARNESS_FILE_LIMIT: u64 = 16 * LIMIT;
const MAX_ROWS: usize = 4000;
const MAX_SOURCES: usize = 1024;

struct Source {
    root: PathBuf,
    relative: &'static str,
    project: Option<String>,
    readers: Vec<String>,
    /// Readers that keep their own Skills here.
    owners: Vec<String>,
    library: bool,
    format: Format,
    ambiguous: bool,
    alternatives: Vec<&'static str>,
}

#[derive(Default)]
struct Sources {
    files: BTreeMap<String, Source>,
    visited: usize,
}

#[derive(Clone, Copy)]
enum Scope<'a> {
    Configs,
    Discovery,
    Packages(&'a str),
}

struct Inventory {
    providers: ProviderRegistry,
    projects: Vec<Project>,
    /// Holds the Skills the app added.
    data: Option<PathBuf>,
}

/// A finished edit, or the one its harness still has to make.
struct Written {
    command: Option<(String, ServerChange)>,
    added: Option<String>,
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
            data: state
                .store
                .as_ref()
                .and_then(|store| store.path.parent())
                .map(Path::to_owned),
        })
    }

    pub fn extension_inventory(&self) -> Result<ExtensionInventory, String> {
        self.inventory_for(None)
    }

    fn inventory_for(&self, packages: Option<&str>) -> Result<ExtensionInventory, String> {
        let context = self.extension_context()?;
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut sources = Sources::default();
        // A missing config layer can affect write safety. Missing a local
        // marketplace or Skill folder cannot disable unrelated config writes.
        let writable = context.collect(
            &mut sources,
            deadline,
            packages.map_or(Scope::Configs, Scope::Packages),
        );
        let partial = (packages.is_none()
            && !context.collect(&mut sources, deadline, Scope::Discovery))
            || !writable;
        let mut result = ExtensionInventory {
            files: Vec::new(),
            comparisons: Vec::new(),
            markets: if packages.is_some() {
                vec![]
            } else {
                context
                    .providers
                    .instance_ids()
                    .into_iter()
                    .filter_map(|id| context.market(&id))
                    .collect()
            },
            partial,
            added_by: self.added_by(),
            sign_in: context
                .providers
                .instance_ids()
                .into_iter()
                .filter(|id| {
                    context
                        .providers
                        .get(id)
                        .is_some_and(|p| p.signs_in_to_servers())
                })
                .collect(),
        };
        let mut rows = 0;
        let mut budget = 16 * LIMIT;
        let mut markets = Vec::new();
        for (id, source) in sources.files {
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
                    if !writable {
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
                && !matches!(err, Error::Missing)
            {
                result.partial = true
            }
        }
        Ok(result)
    }

    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    pub fn change_extension(&self, change: ExtensionChange) -> Result<(), String> {
        let _writer = WRITING.try_lock().map_err(|_| BUSY)?;
        match self.write_extension(change)?.command {
            Some(_) => Err("This change needs the harness.".into()),
            None => Ok(()),
        }
    }

    /// Write a change, or return the one its harness must make with its own command.
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    fn write_extension(&self, change: ExtensionChange) -> Result<Written, String> {
        let mut context = self.extension_context()?;
        let mut list = Sources::default();
        let deadline = Instant::now() + Duration::from_secs(4);
        let removing = matches!(
            change.edit,
            bytebite_code_contracts::ExtensionEdit::RemoveSkill { .. }
        );
        let linking = matches!(
            change.edit,
            bytebite_code_contracts::ExtensionEdit::LinkSkill { .. }
        );
        let available = linking.then(|| context.providers.instance_ids());
        if removing || linking {
            // A harness removed from the app still runs on its own and reads its links.
            context.providers.set_removed([]);
        }
        if !context.collect(&mut list, deadline, Scope::Configs) {
            return Err(STALE.into());
        }
        if matches!(
            change.edit,
            bytebite_code_contracts::ExtensionEdit::SkillRule { .. }
                | bytebite_code_contracts::ExtensionEdit::LinkSkill { .. }
                | bytebite_code_contracts::ExtensionEdit::UnlinkSkill { .. }
                | bytebite_code_contracts::ExtensionEdit::RemoveSkill { .. }
        ) {
            // assignment verifies the specific origin and its revision below.
            if !context.collect(&mut list, deadline, Scope::Discovery) && (removing || linking) {
                return Err(skills::UNCHECKED.into());
            }
        }
        let mut sources = list.files;
        let source = sources
            .remove(&change.id)
            .filter(|source| !source.ambiguous)
            .ok_or(STALE)?;
        if let Some(available) = available {
            if !source.owners.iter().any(|id| available.contains(id)) {
                return Err(STALE.into());
            }
            for reader in &source.readers {
                if available.contains(reader) || source.owners.contains(reader) {
                    continue;
                }
                let provider = context.providers.get(reader).ok_or(STALE)?;
                if provider.extension_sources().iter().any(|entry| {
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
                    return Err("OpenCode can still read this folder. Add it back to review its access before linking.".into());
                }
            }
        }
        if source.change_links(&change.edit, &sources)? {
            let mut state = self.0.lock_state()?;
            for instance in source.readers {
                self.forget_command_catalogs(&mut state, &instance);
            }
            return Ok(Written {
                command: None,
                added: None,
            });
        }
        // A fresh native key prevents an undiscovered config layer from
        // contributing credentials or a command to a new endpoint.
        let mut change = change;
        if let bytebite_code_contracts::ExtensionEdit::CopyServer {
            declaration,
            source_revision,
            server,
            name,
            enabled,
        } = &change.edit
        {
            let origin = sources.get(declaration).ok_or(STALE)?;
            change.edit = bytebite_code_contracts::ExtensionEdit::AddServer {
                name: name.clone(),
                url: origin.copyable_address(source_revision, server)?,
                enabled: *enabled,
            };
        }
        if let bytebite_code_contracts::ExtensionEdit::AddServer { name, url, .. } =
            &mut change.edit
        {
            if name.len() > 40
                || name.is_empty()
                || name.eq_ignore_ascii_case(AGENT_SERVER)
                || name.eq_ignore_ascii_case("codex_apps")
                || name.contains("--bb-")
            {
                return Err("Use a server name of 1 to 40 characters.".into());
            }
            let label = name.clone();
            source.check_server_key(&sources, &label, Some(url))?;
            name.push_str(&format!(
                "--bb-{}",
                &uuid::Uuid::new_v4().simple().to_string()[..16]
            ));
        }
        let added = match &change.edit {
            bytebite_code_contracts::ExtensionEdit::AddServer { name, .. } => Some(name.clone()),
            _ => None,
        };
        let skill_path = source.assignment(&change.edit, &sources)?;
        if source.harness_owned() {
            return Ok(Written {
                command: Some(source.command(&change)?),
                added,
            });
        }
        let storage = context.extension_storage()?;
        let applied = source.apply(
            &change,
            storage,
            || {
                if source.assignment(&change.edit, &sources)? != skill_path {
                    return Err(STALE.into());
                }
                if let bytebite_code_contracts::ExtensionEdit::SetEnabled {
                    extension: ExtensionKind::McpServer,
                    name,
                    enabled: true,
                } = &change.edit
                {
                    source.check_server_key(&sources, name, None)?;
                }
                self.check_extension_binding(&context, &source)
            },
            |writer, text| (writer.edit)(text, &change.edit, skill_path.as_deref()).map(Some),
        )?;
        if let Some(revision) = applied {
            self.advance_skill_guards(&change, &revision, None)?;
        }
        let mut state = self.0.lock_state()?;
        for instance in source.readers {
            self.forget_command_catalogs(&mut state, &instance);
        }
        Ok(Written {
            command: None,
            added,
        })
    }

    fn check_extension_binding(&self, context: &Inventory, source: &Source) -> Result<(), String> {
        let state = self.0.lock_state()?;
        if state.closing
            || state.ordered_projects() != context.projects
            || state.providers.instance_ids() != context.providers.instance_ids()
            || source.readers.iter().any(|id| {
                state.providers.binding_revision(id) != context.providers.binding_revision(id)
            })
        {
            return Err(STALE.into());
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    pub fn change_extension(&self, _: ExtensionChange) -> Result<(), String> {
        Err("Editing native configuration is unavailable on this platform.".into())
    }
}

// A case-only spelling change may name the same directory or a distinct
// sibling, even on the same OS. Only probe plausible aliases on disk.
fn same_directory(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    let similar = path_spelling::same_path(left, right)
        || match (left.to_str(), right.to_str()) {
            (Some(a), Some(b)) if !a.is_ascii() || !b.is_ascii() => {
                use unicode_normalization::UnicodeNormalization;
                a.nfd()
                    .flat_map(char::to_lowercase)
                    .eq(b.nfd().flat_map(char::to_lowercase))
            }
            _ => left.as_os_str().eq_ignore_ascii_case(right.as_os_str()),
        };
    if !similar {
        return false;
    }
    let identity = |path: &Path| OpenWorkspace::open(path)?.identity();
    matches!((identity(left), identity(right)), (Ok(a), Ok(b)) if a == b)
}

impl Inventory {
    fn extension_storage(&self) -> Result<&Path, String> {
        let storage = self.data.as_deref().ok_or(STALE)?;
        // Keep staging and recovery out of the entire project tree, even
        // after a case-only rename of a saved project.
        let resolved = path_spelling::canonical(storage).map_err(|_| STALE)?;
        if !storage.is_absolute() || resolved.ancestors().any(|dir| self.is_project_root(dir)) {
            return Err("Choose an application data folder outside your projects before editing native settings.".into());
        }
        Ok(storage)
    }

    fn is_project_root(&self, home: &Path) -> bool {
        self.projects
            .iter()
            .any(|p| same_directory(home, Path::new(&p.root)))
    }

    fn collect(&self, list: &mut Sources, deadline: Instant, scope: Scope<'_>) -> bool {
        let user = std::env::home_dir();
        let mut partial = false;
        // First, so a scan that stops early still lists the app's own Skills.
        if let Some(data) = self
            .data
            .as_ref()
            .filter(|data| matches!(scope, Scope::Discovery) && data.join("skills").is_dir())
        {
            let id = skill_id(&data.join("skills"));
            list.files.entry(id).or_insert_with(|| Source {
                root: data.clone(),
                relative: "skills",
                project: None,
                readers: Vec::new(),
                owners: Vec::new(),
                library: true,
                format: Format::SkillHome,
                ambiguous: false,
                alternatives: Vec::new(),
            });
        }
        for instance in self.providers.instance_ids() {
            if matches!(scope, Scope::Packages(id) if instance != id) {
                continue;
            }
            if Instant::now() >= deadline || list.files.len() >= MAX_SOURCES {
                return false;
            }
            let Some(adapter) = self.providers.get(&instance) else {
                partial = true;
                continue;
            };
            let profile = adapter.extension_home();
            // Projects already use canonical spelling. Use it for profile
            // comparisons too, but keep no-follow reads on the original path.
            let profile_key = profile
                .as_deref()
                .and_then(|home| path_spelling::canonical(home).ok());
            if matches!(scope, Scope::Packages(_))
                && profile_key
                    .as_deref()
                    .or(profile.as_deref())
                    .is_some_and(|home| self.is_project_root(home))
            {
                // A Project config is never a global package update target.
                return false;
            }
            if profile.is_none()
                && !matches!(scope, Scope::Discovery)
                && adapter
                    .extension_sources()
                    .iter()
                    .any(|entry| matches!(entry.2, Format::Config(_, Some(_))))
            {
                partial = true;
            }
            for &ExtensionSource(location, relative, format) in adapter.extension_sources() {
                let config = matches!(format, Format::Config(..));
                if !match scope {
                    Scope::Packages(_) => config && location == Location::Profile,
                    Scope::Configs => config,
                    Scope::Discovery => !config,
                } {
                    continue;
                }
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
                let mut add = |files: &mut BTreeMap<String, Source>,
                               root: &Path,
                               project: Option<String>| {
                    if !root.is_absolute() {
                        partial = true;
                        return;
                    }
                    let key_root = if location == Location::Profile {
                        profile_key.as_deref().unwrap_or(root)
                    } else {
                        root
                    };
                    // Adapter paths use '/' on every platform. Appending raw
                    // text on Windows can spell the same file with mixed separators.
                    let mut path = key_root.to_owned();
                    path.extend(Path::new(relative).components());
                    // A profile may be the project's own config directory.
                    // Give both scopes one key even when the adapter writes
                    // ".codex" and the on-disk directory is named ".CODEX".
                    if location == Location::Project
                        && config
                        && let (Some(home), Some(parent), Some(name)) =
                            (profile_key.as_deref(), path.parent(), path.file_name())
                        && same_directory(home, parent)
                    {
                        path = home.join(name);
                    }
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
                    let source = files.entry(id).or_insert_with(|| Source {
                        root: root.to_owned(),
                        relative,
                        project: project.clone(),
                        readers: Vec::new(),
                        owners: Vec::new(),
                        library: false,
                        ambiguous: false,
                        alternatives,
                        format,
                    });
                    let shared_skill = matches!(
                        (source.format, format),
                        (
                            Format::SkillDirectory | Format::SkillHome,
                            Format::SkillDirectory | Format::SkillHome
                        )
                    );
                    if source.project != project || (source.relative != relative && !shared_skill) {
                        source.ambiguous = true;
                        // The same physical target has two different scope interpretations.
                        partial = true;
                    } else if !source.readers.contains(&instance) {
                        source.readers.push(instance.clone())
                    }
                    if matches!(format, Format::SkillHome) && !source.owners.contains(&instance) {
                        source.format = format;
                        source.owners.push(instance.clone());
                    }
                };
                match location {
                    Location::Project => {
                        for project in &self.projects {
                            list.visited += 1;
                            if list.visited > MAX_SOURCES
                                || list.files.len() >= MAX_SOURCES
                                || Instant::now() >= deadline
                            {
                                return false;
                            }
                            add(
                                &mut list.files,
                                Path::new(&project.root),
                                Some(project.id.clone()),
                            );
                        }
                    }
                    Location::Profile => {
                        if let Some(dir) = &profile {
                            add(&mut list.files, dir, None)
                        }
                    }
                    Location::User => {
                        if let Some(dir) = &user {
                            add(&mut list.files, dir, None)
                        }
                    }
                }
                if list.files.len() >= MAX_SOURCES {
                    return false;
                }
            }
        }
        !partial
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
        let mut skill_rules = None;
        let (entries, revision, writer) = match self.format {
            Format::Config(read, edit) => {
                let text = match self.read_text(&root, budget) {
                    Ok(text) => Some(text),
                    Err(Error::Missing) if edit.is_some() => None,
                    Err(err) => return Err(err),
                };
                let rows = read(text.as_deref().unwrap_or_default()).ok_or(Error::Io)?;
                if let Some(writer) = edit.filter(|_| self.project.is_none())
                    && let Some(rules) = writer.skill_rules
                {
                    let text = text.as_deref().unwrap_or_default();
                    let rules: Option<BTreeMap<_, _>> = match rules {
                        SkillRules::Paths(read) => read(text).map(|rules| {
                            rules
                                .iter()
                                .map(|(path, on)| (skill_id(path), *on))
                                .collect()
                        }),
                        SkillRules::Names(read) | SkillRules::GuardedNames { read, .. } => {
                            read(text).map(|rules| {
                                rules
                                    .into_iter()
                                    .map(|(name, on)| (format!("name:{name}"), on))
                                    .collect()
                            })
                        }
                    };
                    if rules.as_ref().is_some_and(|rules| rules.len() > MAX_ROWS) {
                        return Err(Error::Limit);
                    }
                    skill_rules = rules;
                }
                let revision = self.revision(&root, text.as_deref())?;
                (rows, revision, edit.filter(|_| CAN_EDIT).map(|w| w.kind))
            }
            Format::Marketplace(_) => return Ok(None),
            Format::SkillDirectory | Format::SkillHome => {
                let own = matches!(self.format, Format::SkillHome) && CAN_EDIT;
                let writer = own.then_some(WriterKind::Skills);
                let directory = match root.entry(path, true) {
                    Err(Error::Missing) if own && self.skill_home_can_be_created(&root) => {
                        return Ok(Some(self.file(id, String::new(), writer, None, Vec::new())));
                    }
                    other => other?,
                };
                let mut entries = Vec::new();
                let mut seen = 0;
                directory.walk_directory_entries(deadline, |item| {
                    seen += 1;
                    if seen > 1000 {
                        return Err(Error::Limit);
                    }
                    let Some((
                        name,
                        kind @ (WorkspaceDirectoryEntryKind::Directory
                        | WorkspaceDirectoryEntryKind::Symlink),
                    )) = item
                    else {
                        return Ok(());
                    };
                    let linked = kind == WorkspaceDirectoryEntryKind::Symlink;
                    match self.skill(&root, name, linked) {
                        Ok(found) => entries.push(LocalExtension {
                            kind: ExtensionKind::Skill,
                            service: None,
                            endpoint: None,
                            address: None,
                            plain: false,
                            skill: Some(found.file),
                            name: name.to_owned(),
                            version: None,
                            enabled: None,
                        }),
                        Err(Error::Missing | Error::Symlink) => (),
                        // A link can name anything. A broken one is not a Skill.
                        Err(_) if linked => (),
                        Err(err) => return Err(err),
                    }
                    Ok(())
                })?;
                root.verify_entry(path, true, &directory)?;
                (entries, String::new(), writer)
            }
        };
        root.verify()?;
        Ok(Some(self.file(id, revision, writer, skill_rules, entries)))
    }

    fn file(
        &self,
        id: String,
        revision: String,
        writer: Option<WriterKind>,
        skill_rules: Option<BTreeMap<String, bool>>,
        entries: Vec<LocalExtension>,
    ) -> ExtensionFile {
        ExtensionFile {
            id,
            instances: self.readers.clone(),
            project_id: self.project.clone(),
            source: self.relative.into(),
            revision,
            writer,
            skill_rules,
            owners: self.owners.clone(),
            library: self.library,
            entries,
        }
    }

    /// A harness that is set up may not have its Skill folder yet.
    fn skill_home_can_be_created(&self, root: &OpenWorkspace) -> bool {
        Path::new(self.relative)
            .parent()
            .is_some_and(|parent| root.entry(parent, true).is_ok())
    }

    /// A Skill folder, or the one a link names. Only its SKILL.md is looked at.
    fn skill(&self, root: &OpenWorkspace, name: &str, linked: bool) -> Result<Skill, Error> {
        let place = Path::new(self.relative).join(name);
        let folder =
            path_spelling::canonical(self.root.join(&place)).map_err(|_| Error::Missing)?;
        let (path, revision) = if linked {
            let target = OpenWorkspace::open(&folder)?;
            let file = Path::new("SKILL.md");
            let entry = target.entry(file, false)?;
            target.verify_entry(file, false, &entry)?;
            (folder.join(file), skill_revision(&target, &entry.revision)?)
        } else {
            let file = place.join("SKILL.md");
            let entry = root.entry(&file, false)?;
            root.verify_entry(&file, false, &entry)?;
            (self.root.join(file), skill_revision(root, &entry.revision)?)
        };
        Ok(Skill {
            file: SkillFile {
                id: skill_id(&path),
                revision,
                origin: skill_id(&folder),
                linked,
            },
            path,
            folder,
        })
    }

    fn read_text(&self, root: &OpenWorkspace, budget: &mut u64) -> Result<String, Error> {
        let path = Path::new(self.relative);
        if self.harness_owned() {
            // Its size says nothing about how much configuration there is to read.
            return Self::read_limited(root, path, &mut { HARNESS_FILE_LIMIT }, HARNESS_FILE_LIMIT);
        }
        Self::read_file(root, path, budget)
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

    /// Only the harness's own command changes this file.
    fn harness_owned(&self) -> bool {
        matches!(self.format, Format::Config(_, Some(w)) if w.kind == WriterKind::UserServers)
    }

    fn read_file(root: &OpenWorkspace, path: &Path, budget: &mut u64) -> Result<String, Error> {
        Self::read_limited(root, path, budget, LIMIT)
    }

    fn read_limited(
        root: &OpenWorkspace,
        path: &Path,
        budget: &mut u64,
        limit: u64,
    ) -> Result<String, Error> {
        let file = root.entry(path, false)?;
        if file.size > limit || file.size > *budget {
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
        // A running harness rewrites this file for unrelated reasons.
        if let Format::Config(
            _,
            Some(ConfigWriter {
                identity: Some(identity),
                ..
            }),
        ) = self.format
        {
            let part = identity(text.unwrap_or_default()).ok_or(Error::Changed)?;
            return Ok(format!(
                "{:x}",
                Sha256::digest(format!("{:?}|{:?}|{part}", root.identity()?, self.readers))
            ));
        }
        let mut digest = Sha256::new();
        digest.update(format!(
            "{:?}|{:?}|{:?}|{}",
            root.identity()?,
            self.project,
            self.readers,
            text.is_some()
        ));
        let parent = Path::new(self.relative).parent().ok_or(Error::Io)?;
        match root.entry(parent, true) {
            Ok(dir) => {
                for number in dir.revision.identity() {
                    digest.update(number.to_le_bytes());
                }
            }
            Err(Error::Missing) if text.is_none() => (),
            Err(error) => return Err(error),
        }
        if text.is_some() {
            let entry = root.entry(Path::new(self.relative), false)?;
            digest.update(format!("{:?}", entry.revision));
        }
        digest.update(text.unwrap_or_default());
        Ok(format!("{:x}", digest.finalize()))
    }
}

struct Skill {
    file: SkillFile,
    /// Its SKILL.md, spelled as the harness reads it.
    path: PathBuf,
    folder: PathBuf,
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
