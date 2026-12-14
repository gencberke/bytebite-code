use crate::{Checkpoint, CheckpointError, GitRepository, IgnoredFiles, Result, git_process};
#[cfg(unix)]
use crate::{object_store, path_spelling::PathSpellings, workspace, workspace_scan};
use std::{collections::BTreeSet, path::Path};
use uuid::Uuid;

#[cfg(unix)]
pub(crate) fn capture(repository: &GitRepository, ignored: IgnoredFiles) -> Result<Checkpoint> {
    repository.ensure_root_scope()?;
    object_store::check_repository_permissions(repository)?;
    let temporary = tempfile::tempdir().map_err(|source| CheckpointError::Io {
        operation: "create private checkpoint index".into(),
        source,
    })?;
    let tree = capture_tree(repository, ignored, temporary.path())?;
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

#[cfg(unix)]
pub(crate) fn capture_tree(
    repository: &GitRepository,
    ignored: IgnoredFiles,
    directory: &Path,
) -> Result<String> {
    let read_index = directory.join("read-index");
    if !repository.identity.copy_index(&read_index)? {
        git_process::checked(
            repository,
            git_process::Location::Database,
            Some(&read_index),
            &["read-tree", "--empty"],
        )?;
    }
    if !git_process::checked(
        repository,
        git_process::Location::Worktree,
        Some(&read_index),
        &["ls-files", "--unmerged", "-z"],
    )?
    .is_empty()
    {
        return Err(CheckpointError::Unsupported(
            "Cannot capture an unmerged Git index".into(),
        ));
    }
    let stages = git_process::checked(
        repository,
        git_process::Location::Worktree,
        Some(&read_index),
        &["ls-files", "--stage", "-z"],
    )?;
    if stages
        .split(|byte| *byte == 0)
        .any(|entry| entry.starts_with(b"160000 "))
    {
        return Err(CheckpointError::Unsupported(
            "Cannot capture a workspace containing Git submodules".into(),
        ));
    }
    if crate::turn_budget::active() {
        return crate::turn_capture::capture(repository, ignored, directory, &read_index, &stages);
    }
    let tracked = stages.split(|byte| *byte == 0).filter_map(|entry| {
        entry
            .iter()
            .position(|byte| *byte == b'\t')
            .map(|position| &entry[position + 1..])
    });
    let mut spellings = PathSpellings::new(repository);
    let mut physical_tracked = Vec::new();
    for path in tracked {
        let (path, _) = spellings.resolve(path)?;
        physical_tracked.push(path);
    }
    let tracked_refs: Vec<&[u8]> = physical_tracked.iter().map(Vec::as_slice).collect();
    workspace_scan::check(repository, &read_index, ignored, &tracked_refs)?;
    let paths = list_paths(repository, &read_index, ignored, true)?;
    let mut selected = BTreeSet::new();
    for path in paths
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let (path, present) = spellings.resolve(path)?;
        if present {
            selected.insert(path);
        }
    }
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

#[cfg(unix)]
pub(crate) fn list_paths(
    repository: &GitRepository,
    index: &Path,
    ignored: IgnoredFiles,
    include_tracked: bool,
) -> Result<Vec<u8>> {
    let mut args = vec!["ls-files", "--others", "--full-name", "-z"];
    if include_tracked {
        args.push("--cached");
    }
    if ignored == IgnoredFiles::RespectGitExcludes {
        args.push("--exclude-standard");
    }
    args.push("--");
    let listing = git_process::output(
        repository,
        git_process::Location::Worktree,
        Some(index),
        &args,
    )?;
    let warning = String::from_utf8_lossy(&listing.stderr).trim().to_string();
    let paths = git_process::check(args.join(" "), listing)?;
    if !warning.is_empty() {
        return Err(CheckpointError::Incomplete(format!(
            "Git could not enumerate the workspace without warnings: {warning}"
        )));
    }
    Ok(paths)
}

#[cfg(unix)]
pub(crate) fn create_objects(directory: &Path) -> Result<std::path::PathBuf> {
    let objects = directory.join("objects");
    std::fs::create_dir(&objects).map_err(|source| CheckpointError::Io {
        operation: "create private Git object staging".into(),
        source,
    })?;
    Ok(objects)
}

#[cfg(unix)]
pub(crate) fn append_index_entry(entries: &mut Vec<u8>, path: &[u8], mode: u32, object: &str) {
    entries.extend_from_slice(format!("{mode:o} {object}\t").as_bytes());
    entries.extend_from_slice(path);
    entries.push(0);
}

#[cfg(not(unix))]
pub(crate) fn capture(_repository: &GitRepository, _ignored: IgnoredFiles) -> Result<Checkpoint> {
    Err(CheckpointError::Unsupported(
        "Checkpoint capture requires Unix file-descriptor APIs".into(),
    ))
}
