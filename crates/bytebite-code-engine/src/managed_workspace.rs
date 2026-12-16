use super::folder_reads::FolderReads;
use super::{Engine, State, id};
use chrono::Utc;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Owns a directory claimed for a first message until its Session commits.
pub(super) struct ManagedWorkspace {
    pub session_id: String,
    path: PathBuf,
    committed: bool,
}

impl ManagedWorkspace {
    fn claim(root: &Path, text: &str) -> Result<Self, String> {
        let failure = |error: std::io::Error| {
            format!(
                "Could not create a managed workspace under {}: {error}",
                root.display()
            )
        };
        let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
            return Err(format!(
                "Could not create a managed workspace under {}",
                root.display()
            ));
        };
        let data_dir =
            bytebite_code_contracts::path_spelling::canonical(parent).map_err(failure)?;
        let scratch = data_dir.join(name);
        match fs::create_dir(&scratch) {
            Ok(()) => {}
            Err(error)
                if error.kind() == ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&scratch).is_ok_and(|metadata| metadata.is_dir()) => {}
            Err(error) => return Err(failure(error)),
        }
        for parent in scratch.ancestors() {
            match fs::symlink_metadata(parent.join(".git")) {
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(failure(error)),
                Ok(_) => {
                    return Err(format!(
                        "Managed workspaces require an application data directory outside a Git repository: {}",
                        scratch.display()
                    ));
                }
            }
        }
        let words = text
            .split(|character: char| !character.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .take(5)
            .map(|word| &word[..word.len().min(48)])
            .collect::<Vec<_>>()
            .join("-")
            .to_ascii_lowercase();
        let words = words.get(..48).unwrap_or(&words).trim_end_matches('-');
        let date = Utc::now().date_naive();
        let label = if words.is_empty() {
            date.to_string()
        } else {
            format!("{date}-{words}")
        };
        let session_id = id();
        let suffix = &session_id[session_id.len() - 8..];
        let full_id = session_id.replace('-', "");
        let full_name = format!("{label}-{full_id}");
        let names = [format!("{label}-{suffix}"), full_name.clone()]
            .into_iter()
            .chain(std::iter::repeat_with(|| {
                format!("{full_name}-{}", &id()[..8])
            }));
        for name in names {
            let path = scratch.join(name);
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        session_id,
                        path,
                        committed: false,
                    });
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(failure(error)),
            }
        }
        unreachable!("workspace names are generated until a folder is claimed")
    }

    pub(super) fn location(&self) -> PathBuf {
        self.path.clone()
    }

    fn path(&self) -> Result<String, String> {
        if !super::directory_identity::directory_unchanged(&self.path) {
            return Err(format!(
                "The managed workspace changed before launch: {}",
                self.path.display()
            ));
        }
        self.path
            .to_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("Unsupported workspace path: {}", self.path.display()))
    }

    pub fn keep(mut self) {
        self.committed = true;
    }
}

impl Drop for ManagedWorkspace {
    fn drop(&mut self) {
        // A rejected launch can release an empty directory, never any files in it.
        if !self.committed && self.path().is_ok() {
            let _ = fs::remove_dir(&self.path);
        }
    }
}

impl Engine {
    pub(super) fn requires_managed_workspace(&self) -> bool {
        self.0.managed_workspace_root.is_some() && self.0.fixture_workspace.as_os_str().is_empty()
    }

    pub(super) fn first_session_workspace(
        &self,
        state: &State,
        text: &str,
        managed: &mut Option<ManagedWorkspace>,
        reads: &FolderReads,
    ) -> Result<String, String> {
        let draft = state.draft.as_ref();
        let project_id = draft.and_then(|draft| draft.project_id.as_ref());
        let workspace = draft
            .map(|draft| Path::new(&draft.workspace))
            .unwrap_or(&self.0.fixture_workspace);
        if project_id.is_none()
            && workspace.as_os_str().is_empty()
            && let Some(root) = self.0.managed_workspace_root.as_deref()
        {
            self.validate_launch_setup(state, reads)?;
            if let Some(workspace) = managed.as_ref() {
                return workspace.path();
            }
            // The folder is created under the application data directory, beside
            // the store the lock writes anyway, and only for a send that can start.
            return managed.insert(ManagedWorkspace::claim(root, text)?).path();
        }

        let canonical = reads
            .directory(workspace)
            .ok_or_else(|| {
                format!(
                    "Choose an existing workspace directory: {}",
                    workspace.display()
                )
            })?
            .to_string_lossy()
            .into_owned();
        if project_id.is_some_and(|id| {
            state
                .projects
                .get(id)
                .is_none_or(|project| project.root != canonical)
        }) {
            return Err(format!(
                "The Project folder no longer matches its workspace: {}",
                workspace.display()
            ));
        }
        if project_id.is_none() && self.requires_managed_workspace() {
            return Err("Choose a Project or use a managed workspace".into());
        }
        self.validate_launch_setup(state, reads)?;
        Ok(canonical)
    }

    fn validate_launch_setup(&self, state: &State, reads: &FolderReads) -> Result<(), String> {
        let Some(draft) = state.draft.as_ref() else {
            return Ok(());
        };
        if state
            .providers
            .checked(&draft.provider_instance, |home| reads.home_unchanged(home))
            .is_none()
        {
            return Err("The selected provider instance is unavailable".into());
        }
        if !Self::valid_work_modes(state, &draft.provider_instance, draft.work_modes.as_ref()) {
            return Err("The selected work mode is no longer supported".into());
        }
        let requires_setup = state
            .providers
            .descriptor(&draft.provider_instance)
            .is_some_and(|descriptor| descriptor.requires_setup);
        if requires_setup
            && (draft.checking
                || draft.availability.is_none()
                || draft.selection.is_none()
                || draft.error.is_some())
        {
            return Err("Complete provider setup before sending a message".into());
        }
        Ok(())
    }
}
