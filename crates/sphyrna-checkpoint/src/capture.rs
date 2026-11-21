use crate::{
    Checkpoint, CheckpointError, GitRepository, IgnoredFiles, Result, git_process, object_store,
    path_spelling::PathSpellings, workspace, workspace_scan,
};
use std::{collections::BTreeSet, path::Path};
use uuid::Uuid;

#[cfg(unix)]
pub(crate) fn capture(repository: &GitRepository, ignored: IgnoredFiles) -> Result<Checkpoint> {
    repository.ensure_root_scope()?;
    object_store::check_repository_permissions(repository)?;
    let root = &repository.root;
    let temporary = tempfile::tempdir().map_err(|source| CheckpointError::Io {
        operation: "create private checkpoint index".into(),
        source,
    })?;
    let read_index = temporary.path().join("read-index");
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
    let tracked: Vec<&[u8]> = stages
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            entry
                .iter()
                .position(|byte| *byte == b'\t')
                .map(|position| &entry[position + 1..])
        })
        .collect();
    let mut spellings = PathSpellings::new(repository);
    let mut physical_tracked = Vec::new();
    for path in tracked {
        if let Some(path) = spellings.resolve(path, true)? {
            physical_tracked.push(path);
        }
    }
    let tracked_refs: Vec<&[u8]> = physical_tracked.iter().map(Vec::as_slice).collect();
    workspace_scan::check(repository, &read_index, ignored, &tracked_refs)?;
    let mut args = vec!["ls-files", "--cached", "--others", "--full-name", "-z"];
    if ignored == IgnoredFiles::RespectGitExcludes {
        args.push("--exclude-standard");
    }
    args.push("--");
    let listing = git_process::output(
        repository,
        git_process::Location::Worktree,
        Some(&read_index),
        &args,
    )?;
    let warning = String::from_utf8_lossy(&listing.stderr).trim().to_string();
    let paths = git_process::check(args.join(" "), listing)?;
    if !warning.is_empty() {
        return Err(CheckpointError::Incomplete(format!(
            "Git could not enumerate the workspace without warnings: {warning}"
        )));
    }
    let mut selected = BTreeSet::new();
    for path in paths
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        if let Some(path) = spellings.resolve(path, false)? {
            selected.insert(path);
        }
    }
    let index = temporary.path().join("index");
    let objects = temporary.path().join("objects");
    std::fs::create_dir(&objects).map_err(|source| CheckpointError::Io {
        operation: "create private Git object staging".into(),
        source,
    })?;
    git_process::checked(
        repository,
        git_process::Location::Database,
        Some(&index),
        &["read-tree", "--empty"],
    )?;
    let mut index_entries = Vec::new();
    for path in selected {
        let relative = git_process::os_string(path.clone())?;
        let relative = Path::new(&relative);
        if let Some((mode, object)) = workspace::hash_entry(repository, &objects, relative)? {
            index_entries.extend_from_slice(format!("{mode:o} {object}\t").as_bytes());
            index_entries.extend_from_slice(&path);
            index_entries.push(0);
        }
    }
    git_process::with_input(
        repository,
        &index,
        &objects,
        &["update-index", "-z", "--index-info"],
        &index_entries,
    )?;
    let tree = git_process::object_id(&git_process::checked_with_objects(
        repository,
        &index,
        &objects,
        &["write-tree"],
    )?)?;
    let reference = format!("refs/bytebite-code/checkpoints/{}", Uuid::new_v4());
    object_store::publish(repository, &objects, &reference, &tree)?;
    Ok(Checkpoint {
        root: root.clone(),
        reference,
        tree,
        binding: repository.identity.binding.clone(),
    })
}

#[cfg(not(unix))]
pub(crate) fn capture(_repository: &GitRepository, _ignored: IgnoredFiles) -> Result<Checkpoint> {
    Err(CheckpointError::Unsupported(
        "Checkpoint capture requires Unix file-descriptor APIs".into(),
    ))
}
