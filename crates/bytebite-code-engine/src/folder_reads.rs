//! The folder reads a command needs, made before it takes the engine state lock.
//!
//! A chosen workspace, a Project folder or a provider profile folder can sit on
//! a slow or stalled mount. Reading it under the lock held every other command,
//! Stop and Quit included (GEN-157). A command first names the folders it will
//! read, from a short look at the state; they are read with the lock released;
//! then, under the lock, the command names them again and uses the answers only
//! when nothing it reads changed meanwhile. Otherwise it reads again.
use super::{
    Engine, State, directory_identity, draft,
    managed_workspace::ManagedWorkspace,
    session_worktrees::{self, LaunchCheckout},
};
use bytebite_code_contracts::{Command, WorkspaceCheckout, WorkspaceChoice};
use bytebite_code_provider::Provider;
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

/// Folders a command reads: compared under the lock with what was read.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct FolderQuery {
    /// Chosen folders: what each resolves to, and the checkout there.
    directories: BTreeSet<PathBuf>,
    /// Named profile folders whose identity is checked.
    profile_homes: BTreeSet<PathBuf>,
    /// The provider configuration directory a first message records.
    configuration: Option<ConfigurationQuery>,
    /// A worktree choice made in a folder: an existing worktree to verify or
    /// a base to resolve for a new one (GEN-74).
    worktree: Option<(PathBuf, WorkspaceChoice)>,
}

#[derive(Clone, PartialEq, Eq)]
struct ConfigurationQuery {
    instance: String,
    binding: Option<String>,
    target: FirstTarget,
}

#[derive(Clone, PartialEq, Eq)]
enum FirstTarget {
    Folder(PathBuf),
    /// A folder claimed under the application data directory.
    Managed,
}

impl FolderQuery {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub(super) struct FolderRequest {
    query: FolderQuery,
    /// Answers the configuration directory; captured with the query.
    adapter: Option<Arc<dyn Provider>>,
}

impl FolderRequest {
    pub(super) fn query(&self) -> &FolderQuery {
        &self.query
    }
}

/// Answers to a command's folder reads, made outside the engine state lock.
#[derive(Default)]
pub(super) struct FolderReads {
    pub(super) reviewed_transcript: Option<PathBuf>,
    query: Option<FolderQuery>,
    directories: HashMap<PathBuf, Option<PathBuf>>,
    checkouts: HashMap<PathBuf, Option<WorkspaceCheckout>>,
    homes: HashMap<PathBuf, bool>,
    configuration: Option<(PathBuf, Option<PathBuf>)>,
    launch: Option<Result<Option<LaunchCheckout>, String>>,
}

/// A worktree choice resolved by a command's first pass, carried to the pass
/// after the provider check so it is only rechecked there, not read again.
#[derive(Clone)]
pub(super) struct ResolvedLaunch {
    asked: (PathBuf, WorkspaceChoice),
    result: Result<Option<LaunchCheckout>, String>,
}

/// The refusal when a command's folders kept changing while they were read.
pub(super) const FOLDERS_CHANGED: &str = "The folder changed while it was read. Try again.";

impl FolderReads {
    /// Whether these answers belong to the folders the command reads now.
    pub(super) fn covers(&self, query: &FolderQuery) -> bool {
        query.is_empty() || self.query.as_ref() == Some(query)
    }

    /// Reads every folder in the request. Blocking: never under the lock.
    pub(super) fn read(
        request: FolderRequest,
        managed: &Option<ManagedWorkspace>,
        worktree_root: Option<&Path>,
        carried: Option<&ResolvedLaunch>,
    ) -> Self {
        let FolderRequest { query, adapter } = request;
        let mut reads = Self::default();
        for path in &query.directories {
            let directory = directory_identity::existing_directory(path);
            reads.read_checkout(path);
            if let Some(directory) = &directory {
                reads.read_checkout(directory);
            }
            reads.directories.insert(path.clone(), directory);
        }
        for home in &query.profile_homes {
            reads
                .homes
                .insert(home.clone(), directory_identity::directory_unchanged(home));
        }
        if let (Some(configuration), Some(adapter)) = (&query.configuration, adapter) {
            let workspace = match &configuration.target {
                FirstTarget::Folder(path) => reads.directories.get(path).cloned().flatten(),
                // Claimed under the lock by the first pass; the second pass,
                // after the provider check, reads beside the claimed folder.
                FirstTarget::Managed => managed.as_ref().map(ManagedWorkspace::location),
            };
            reads.configuration = workspace.map(|workspace| {
                let directory = adapter.configuration_directory(&workspace);
                (workspace, directory)
            });
        }
        if let Some(asked @ (folder, choice)) = &query.worktree {
            let carried = carried
                .filter(|carried| carried.asked == *asked)
                .and_then(|carried| match &carried.result {
                    Ok(Some(launch)) if session_worktrees::still_resolves(launch) => {
                        Some(carried.result.clone())
                    }
                    _ => None,
                });
            reads.launch = Some(carried.unwrap_or_else(|| {
                session_worktrees::resolve_launch(folder, choice, worktree_root)
            }));
        }
        reads.query = Some(query);
        reads
    }

    fn read_checkout(&mut self, path: &Path) {
        if !self.checkouts.contains_key(path) {
            let checkout = draft::checkout_for(&path.to_string_lossy());
            self.checkouts.insert(path.to_owned(), checkout);
        }
    }

    /// The worktree choice these reads resolved, for the command's next pass.
    pub(super) fn resolved_launch(&self) -> Option<ResolvedLaunch> {
        Some(ResolvedLaunch {
            asked: self.query.as_ref()?.worktree.clone()?,
            result: self.launch.clone()?,
        })
    }

    /// What a chosen folder resolved to: its canonical path when it is a directory.
    pub(super) fn directory(&self, path: impl AsRef<Path>) -> Option<PathBuf> {
        self.directories.get(path.as_ref()).cloned().flatten()
    }

    /// The Git checkout read at a chosen folder or at what it resolved to.
    pub(super) fn checkout(&self, path: impl AsRef<Path>) -> Option<WorkspaceCheckout> {
        self.checkouts.get(path.as_ref()).cloned().flatten()
    }

    /// Whether a named profile folder was unchanged when it was read.
    pub(super) fn home_unchanged(&self, home: &Path) -> bool {
        self.homes.get(home).copied().unwrap_or(false)
    }

    /// What a worktree choice made in `folder` resolved to.
    pub(super) fn launch_checkout(
        &self,
        folder: &Path,
        choice: &WorkspaceChoice,
    ) -> Result<Option<LaunchCheckout>, String> {
        let asked = self
            .query
            .as_ref()
            .and_then(|query| query.worktree.as_ref())
            .is_some_and(|(read, read_choice)| read == folder && read_choice == choice);
        match &self.launch {
            Some(result) if asked => result.clone(),
            _ => Err(FOLDERS_CHANGED.into()),
        }
    }

    /// The configuration directory read for a first message in this workspace.
    pub(super) fn configuration_directory(
        &self,
        workspace: &Path,
    ) -> Result<Option<PathBuf>, String> {
        match &self.configuration {
            Some((read, directory)) if read == workspace => Ok(directory.clone()),
            _ => Err(FOLDERS_CHANGED.into()),
        }
    }
}

impl Engine {
    /// The folders `command` will read under the lock, named from the current state.
    pub(super) fn folder_request(&self, state: &State, command: &Command) -> FolderRequest {
        let mut query = FolderQuery::default();
        let mut adapter = None;
        let draft = state.draft.as_ref();
        let draft_workspace = || {
            draft
                .map(|draft| PathBuf::from(&draft.workspace))
                .unwrap_or_else(|| self.0.fixture_workspace.clone())
        };
        match command {
            Command::SelectProvider {
                provider_instance, ..
            } if draft.is_none_or(|draft| draft.provider_instance != *provider_instance) => {
                query.directories.insert(draft_workspace());
            }
            Command::Configure {
                workspace,
                project_id,
                ..
            } => {
                let target = match project_id {
                    Some(id) => state.projects.get(id).map(|project| project.root.clone()),
                    None => Some(workspace.clone()),
                };
                let managed = project_id.is_none()
                    && target.as_deref() == Some("")
                    && self.0.managed_workspace_root.is_some();
                if let Some(target) = target.filter(|_| !managed) {
                    query.directories.insert(target.into());
                }
            }
            Command::RecheckProvider {
                provider_instance, ..
            } => {
                if let Some(draft) = draft.filter(|draft| {
                    draft.provider_instance == *provider_instance && !draft.workspace.is_empty()
                }) {
                    query.directories.insert(draft.workspace.clone().into());
                }
            }
            Command::AddProject { folder, .. } | Command::PromoteFolder { folder, .. } => {
                query.directories.insert(folder.into());
            }
            Command::AddProviderProfile { config, .. }
            | Command::EditProviderProfile { config, .. } => {
                let home = Path::new(&config.config_home);
                if home.is_absolute() {
                    query.directories.insert(home.to_owned());
                }
            }
            Command::InstallProvider {
                provider_instance, ..
            }
            | Command::SignInProvider {
                provider_instance, ..
            } => {
                query
                    .profile_homes
                    .extend(state.providers.profile_home(provider_instance));
            }
            Command::StartSession { .. } => {
                let instance = draft.map_or_else(
                    || state.providers.primary_id().to_owned(),
                    |draft| draft.provider_instance.clone(),
                );
                if draft.is_some() {
                    query
                        .profile_homes
                        .extend(state.providers.profile_home(&instance));
                }
                let workspace = draft_workspace();
                let managed = self.0.managed_workspace_root.is_some()
                    && draft.is_none_or(|draft| draft.project_id.is_none())
                    && workspace.as_os_str().is_empty();
                if let Some(choice) = draft
                    .and_then(|draft| draft.workspace_choice.clone())
                    .filter(|choice| !managed && *choice != WorkspaceChoice::Checkout)
                {
                    query.worktree = Some((workspace.clone(), choice));
                }
                let target = if managed {
                    FirstTarget::Managed
                } else {
                    query.directories.insert(workspace.clone());
                    FirstTarget::Folder(workspace)
                };
                adapter = state.providers.adapter(&instance);
                query.configuration = Some(ConfigurationQuery {
                    binding: state
                        .providers
                        .binding_revision(&instance)
                        .map(str::to_owned),
                    instance,
                    target,
                });
            }
            // Only the checkout choice reads the draft folder's checkout; an
            // existing worktree is verified by its launch read alone, and a new
            // one reads nothing until the first message.
            Command::ChooseDraftWorkspace {
                choice: choice @ WorkspaceChoice::ExistingWorktree { .. },
                ..
            } => {
                query.worktree = Some((draft_workspace(), choice.clone()));
            }
            Command::ChooseDraftWorkspace {
                choice: WorkspaceChoice::Checkout,
                ..
            } => {
                query.directories.insert(draft_workspace());
            }
            Command::SendMessage { session_id, .. } => {
                if let Some((binding, base)) = state
                    .sessions
                    .get(session_id)
                    .and_then(|session| Self::not_created(&session.summary))
                {
                    query.worktree = Some((
                        binding.checkout_folder.clone().into(),
                        WorkspaceChoice::NewWorktree { base },
                    ));
                }
            }
            _ => {}
        }
        FolderRequest { query, adapter }
    }
}
