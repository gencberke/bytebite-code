//! Keep unverified bytes outside the workspace, on the destination volume.
use super::*;
use bytebite_code_checkpoint::workspace_tree::ReplacementError;
use bytebite_code_runtime::private_directory;

struct Private {
    base: OpenWorkspace,
    pin: Option<File>,
    path: PathBuf,
    sibling: bool,
}

impl Private {
    fn create(path: &Path, target: WorkspaceIdentity, sibling: bool) -> Result<Self> {
        let base = open(path)?;
        if !identity(&base)?.same_volume(target) {
            return Err(FAILED.into());
        }
        let path = path.join(format!(".bytebite-{}", Uuid::new_v4()));
        let pin = private_directory(&path).map_err(|_| FAILED)?;
        Ok(Self {
            base,
            pin: Some(pin),
            path,
            sibling,
        })
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        // The pinned parent survives cleanup. Remove only an empty directory:
        // a displaced version retained after a conflict must stay available.
        if self.base.verify().is_ok() {
            drop(self.pin.take());
            let _ = std::fs::remove_dir(&self.path);
        }
    }
}

pub(super) struct Stage {
    pub(super) file: tempfile::NamedTempFile,
    directory: Private,
}

impl Stage {
    pub(super) fn create(r: &Request, folder: &OpenWorkspace, _: bool) -> Result<Self> {
        let target = identity(folder)?;
        let tmp = std::env::temp_dir().canonicalize().ok();
        let directory = r
            .workspace
            .parent()
            .into_iter()
            .chain(tmp.as_deref())
            .filter(|p| !p.starts_with(&r.workspace))
            .find_map(|path| Private::create(path, target, Some(path) == r.workspace.parent()).ok())
            .ok_or(FAILED)?;
        let file = tempfile::Builder::new()
            .make_in(&directory.path, |p| {
                File::options()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(p)
            })
            .map_err(|_| FAILED)?;
        Ok(Self { file, directory })
    }

    pub(super) fn publish(
        self,
        folder: &OpenWorkspace,
        path: &Path,
        expected: Option<EntryRevision>,
        admit: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        folder.verify().map_err(|_| CHANGED)?;
        let staged = self.file.into_temp_path();
        if let Some(revision) = expected {
            let guard = folder
                .guard_replacement(path.file_name().ok_or(UNSAFE)?, revision)
                .map_err(|_| CHANGED)?;
            admit()?;
            guard.publish(&staged).map_err(|error| match error {
                ReplacementError::Write => FAILED.to_owned(),
                ReplacementError::Recovery(name) => {
                    let place = if self.directory.sibling { "beside the workspace folder" } else { "in the host's temporary folder" };
                    let directory = self.directory.path.file_name().unwrap().to_string_lossy();
                    format!("File conflict. Check the destination before retrying. On the host, inspect {directory}/{name} {place} to recover the preserved version.")
                }
            })?;
        } else {
            admit()?;
            staged.persist_noclobber(path).map_err(|_| FAILED)?;
        }
        Ok(())
    }
}
