use crate::{Checkpoint, CheckpointError, GitRepository, IgnoredFiles, Result, git_process};
#[cfg(unix)]
use crate::{object_store, path_spelling::PathSpellings, workspace, workspace_scan};
#[cfg(unix)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use uuid::Uuid;

#[cfg(unix)]
pub(crate) fn capture(repository: &GitRepository, ignored: IgnoredFiles) -> Result<Checkpoint> {
    repository.ensure_root_scope()?;
    check_repository_permissions(repository)?;
    let temporary = tempfile::tempdir().map_err(|source| CheckpointError::Io {
        operation: "create private checkpoint index".into(),
        source,
    })?;
    let (index, stages) = read_index(repository, temporary.path())?;
    let tree = published_tree(repository, ignored, temporary.path(), &index, &stages)?;
    let reference = format!("refs/bytebite-code/checkpoints/{}", Uuid::new_v4());
    object_store::publish(
        repository,
        &temporary.path().join("objects"),
        &reference,
        &tree,
    )?;
    Ok(Checkpoint {
        root: repository.root.clone(),
        reference,
        tree,
        binding: repository.identity.binding.clone(),
    })
}

pub(crate) fn check_repository_permissions(repository: &GitRepository) -> Result<()> {
    let output = git_process::output(
        repository,
        git_process::Location::Worktree,
        None,
        &["config", "--null", "--get", "core.sharedRepository"],
    )?;
    match output.status.code() {
        Some(1) if output.stdout.is_empty() => Ok(()),
        Some(0) => {
            let value = output
                .stdout
                .strip_suffix(&[0])
                .ok_or_else(|| CheckpointError::Invalid("Invalid Git shared setting".into()))?;
            if [b"false".as_slice(), b"no", b"off", b"0", b"umask"]
                .iter()
                .any(|allowed| value.eq_ignore_ascii_case(allowed))
            {
                Ok(())
            } else {
                Err(CheckpointError::Unsupported(
                    "Checkpoint publication does not support shared Git repository permissions"
                        .into(),
                ))
            }
        }
        _ => git_process::check("config core.sharedRepository".into(), output).map(|_| ()),
    }
}

/// Copy the worktree's index into `directory` and list its entries as
/// `git ls-files --stage -z` prints them.
pub(crate) fn read_index(
    repository: &GitRepository,
    directory: &Path,
) -> Result<(PathBuf, Vec<u8>)> {
    let read_index = directory.join("read-index");
    if !repository.identity.copy_index(&read_index)? {
        git_process::checked(
            repository,
            git_process::Location::Database,
            Some(&read_index),
            &["read-tree", "--empty"],
        )?;
    }
    let stages = git_process::checked(
        repository,
        git_process::Location::Worktree,
        Some(&read_index),
        &["ls-files", "--stage", "-z"],
    )?;
    // `<mode> <object> <stage>`: a stage other than 0 is an unmerged path.
    let headers = || {
        stages
            .split(|byte| *byte == 0)
            .filter_map(|entry| entry.split(|byte| *byte == b'\t').next())
            .filter(|header| !header.is_empty())
    };
    if headers().any(|header| !header.ends_with(b" 0")) {
        return Err(CheckpointError::Unsupported(
            "Cannot capture an unmerged Git index".into(),
        ));
    }
    if headers().any(|header| header.starts_with(b"160000 ")) {
        return Err(CheckpointError::Unsupported(
            "Cannot capture a workspace containing Git submodules".into(),
        ));
    }
    Ok((read_index, stages))
}

/// The tree of a checkpoint published into the repository itself, outside a
/// bounded Turn operation.
#[cfg(unix)]
fn published_tree(
    repository: &GitRepository,
    ignored: IgnoredFiles,
    directory: &Path,
    read_index: &Path,
    stages: &[u8],
) -> Result<String> {
    let tracked = stages.split(|byte| *byte == 0).filter_map(|entry| {
        entry
            .iter()
            .position(|byte| *byte == b'\t')
            .map(|position| &entry[position + 1..])
    });
    let mut spellings = PathSpellings::new(repository);
    let mut physical = BTreeSet::new();
    let mut selected = BTreeSet::new();
    for path in tracked {
        let (path, present) = spellings.resolve(path)?;
        if present {
            selected.insert(path.clone());
        }
        physical.insert(path);
    }
    let physical = physical.iter().map(Vec::as_slice).collect();
    let untracked =
        workspace_scan::untracked(repository, read_index, ignored, &physical, &mut spellings)?;
    selected.extend(
        untracked
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(<[u8]>::to_vec),
    );
    let index = directory.join("index");
    let objects = create_objects(directory)?;
    git_process::checked(
        repository,
        git_process::Location::Database,
        Some(&index),
        &["read-tree", "--empty"],
    )?;
    let mut entries = Vec::new();
    for path in selected {
        let relative = git_process::os_string(path.clone())?;
        if let Some((mode, object)) =
            workspace::hash_entry(repository, &objects, Path::new(&relative))?
        {
            append_index_entry(&mut entries, &path, mode, &object);
        }
    }
    git_process::with_input(
        repository,
        &index,
        &objects,
        &["update-index", "-z", "--index-info"],
        &entries,
    )?;
    git_process::object_id(&git_process::checked_with_objects(
        repository,
        &index,
        &objects,
        &["write-tree"],
    )?)
}

pub(crate) fn create_objects(directory: &Path) -> Result<PathBuf> {
    let objects = directory.join("objects");
    std::fs::create_dir(&objects).map_err(|source| CheckpointError::Io {
        operation: "create private Git object staging".into(),
        source,
    })?;
    Ok(objects)
}

pub(crate) fn append_index_entry(entries: &mut Vec<u8>, path: &[u8], mode: u32, object: &str) {
    entries.extend_from_slice(format!("{mode:o} {object}\t").as_bytes());
    entries.extend_from_slice(path);
    entries.push(0);
}

#[cfg(not(unix))]
pub(crate) fn capture(_repository: &GitRepository, _ignored: IgnoredFiles) -> Result<Checkpoint> {
    Err(unsupported())
}

#[cfg(not(unix))]
fn unsupported() -> CheckpointError {
    CheckpointError::Unsupported(
        "A checkpoint published into the repository is not available on this platform; \
         Turn checkpoints are"
            .into(),
    )
}
