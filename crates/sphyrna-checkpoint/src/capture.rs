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
    let tracked: Vec<&[u8]> = stages
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            entry
                .iter()
                .position(|byte| *byte == b'\t')
                .map(|position| &entry[position + 1..])
        })
        .collect();
    if crate::turn_budget::active() && tracked.len() > 4096 {
        return Err(crate::turn_budget::limit("tracked path"));
    }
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
            if crate::turn_budget::active() && selected.len() > 4096 {
                return Err(crate::turn_budget::limit("selected path"));
            }
        }
    }
    let index = directory.join("index");
    let objects = directory.join("objects");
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
    let index_entries = if crate::turn_budget::active() {
        stage_turn_entries(repository, &objects, directory, selected)?
    } else {
        let mut entries = Vec::new();
        for path in selected {
            let relative = git_process::os_string(path.clone())?;
            if let Some((mode, object)) =
                workspace::hash_entry(repository, &objects, Path::new(&relative))?
            {
                append_index_entry(&mut entries, &path, mode, &object);
            }
        }
        entries
    };
    git_process::with_input(
        repository,
        &index,
        &objects,
        &["update-index", "-z", "--index-info"],
        &index_entries,
    )?;
    git_process::object_id(&git_process::checked_with_objects(
        repository,
        &index,
        &objects,
        &["write-tree"],
    )?)
}

#[cfg(unix)]
fn append_index_entry(entries: &mut Vec<u8>, path: &[u8], mode: u32, object: &str) {
    entries.extend_from_slice(format!("{mode:o} {object}\t").as_bytes());
    entries.extend_from_slice(path);
    entries.push(0);
}

/// Hash a bounded batch of private copies. Git never opens workspace paths
/// here, so descriptor-based capture and mutation checks still happen first.
#[cfg(unix)]
fn stage_turn_entries(
    repository: &GitRepository,
    objects: &Path,
    directory: &Path,
    selected: BTreeSet<Vec<u8>>,
) -> Result<Vec<u8>> {
    let staging = directory.join("files");
    let io = |source| CheckpointError::Io {
        operation: "stage private Turn checkpoint contents".into(),
        source,
    };
    std::fs::create_dir(&staging).map_err(io)?;
    let mut input = Vec::new();
    let mut materialized = Vec::new();
    for path in selected {
        crate::turn_budget::visit()?;
        let relative = git_process::os_string(path.clone())?;
        let destination = staging.join(materialized.len().to_string());
        if let Some((mode, ())) =
            workspace::read_entry(repository, Path::new(&relative), |reader| {
                let mut file = std::fs::File::create(&destination).map_err(io)?;
                crate::turn_budget::copy(reader, &mut file, "read workspace file")
            })?
        {
            git_process::quote_path(destination.as_os_str(), &mut input);
            input.push(b'\n');
            materialized.push((path, mode));
        }
    }

    let output = git_process::bounded_with_objects(
        repository,
        None,
        objects,
        &["hash-object", "--no-filters", "-w", "--stdin-paths"],
        Some(input),
    )?;
    let mut hashes = output.split_inclusive(|byte| *byte == b'\n');
    let mut entries = Vec::new();
    for (path, mode) in materialized {
        let hash = hashes.next().ok_or_else(|| {
            CheckpointError::Incomplete("Git omitted an object for a Turn checkpoint file".into())
        })?;
        append_index_entry(&mut entries, &path, mode, &git_process::object_id(hash)?);
    }
    if hashes.next().is_some() {
        return Err(CheckpointError::Invalid(
            "Git returned extra Turn checkpoint object IDs".into(),
        ));
    }
    std::fs::remove_dir_all(staging).map_err(io)?;
    Ok(entries)
}

#[cfg(not(unix))]
pub(crate) fn capture(_repository: &GitRepository, _ignored: IgnoredFiles) -> Result<Checkpoint> {
    Err(CheckpointError::Unsupported(
        "Checkpoint capture requires Unix file-descriptor APIs".into(),
    ))
}
