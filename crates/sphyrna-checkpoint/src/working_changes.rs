//! Current Git state; independent of checkpoint capture and publication.
use crate::Result;
use sphyrna_contracts::WorkspaceChangesData;
use std::path::Path;

pub fn read_workspace_changes(workspace: &Path) -> Result<WorkspaceChangesData> {
    #[cfg(unix)]
    {
        current::read(workspace, false)
    }
    #[cfg(not(unix))]
    {
        let _ = workspace;
        Ok(WorkspaceChangesData::Unavailable {
            message: "Workspace previews require Unix file APIs".into(),
        })
    }
}

/// Read a persisted Session workspace, whose path was saved in canonical form.
pub fn read_saved_session_workspace_changes(workspace: &Path) -> Result<WorkspaceChangesData> {
    #[cfg(unix)]
    {
        current::read(workspace, true)
    }
    #[cfg(not(unix))]
    {
        read_workspace_changes(workspace)
    }
}

#[cfg(unix)]
mod current {
    use super::*;
    use crate::{
        CheckpointError,
        git_read::{self, ReadOutput},
        working_file,
    };
    use sphyrna_contracts::{
        WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceFileChange,
        WorkspacePatchAvailability as Availability,
    };
    use std::{
        collections::{BTreeSet, HashMap},
        ffi::CString,
        fs::{File, OpenOptions},
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::{
                ffi::OsStrExt,
                fs::{MetadataExt, OpenOptionsExt},
            },
        },
        path::{Component, PathBuf},
        time::{Duration, Instant},
    };

    const META: usize = 1024 * 1024;
    const FILE_BYTES: usize = 1024 * 1024;
    const PATCH_BYTES: usize = 256 * 1024;
    const TOTAL_BYTES: usize = 2 * 1024 * 1024;
    const MAX_ENTRIES: usize = 200;
    const STATUS: &[&str] = &[
        "status",
        "--porcelain=v2",
        "-z",
        "--untracked-files=all",
        "--no-renames",
        "--ignore-submodules=dirty",
        "--ignored=no",
        "--",
    ];

    struct Entry {
        file: WorkspaceFileChange,
        path: String,
        old: Option<String>,
        new: Option<String>,
    }
    fn invalid(message: &str) -> CheckpointError {
        CheckpointError::Invalid(message.into())
    }
    fn text(value: &[u8]) -> Result<&str> {
        std::str::from_utf8(value).map_err(|_| invalid("Git returned a non-UTF-8 path or patch"))
    }
    fn oid(value: &[u8]) -> Result<Option<String>> {
        if !matches!(value.len(), 40 | 64) || !value.iter().all(u8::is_ascii_hexdigit) {
            return Err(invalid("Invalid Git object identity"));
        }
        Ok((!value.iter().all(|byte| *byte == b'0'))
            .then(|| String::from_utf8(value.to_vec()).unwrap()))
    }
    fn file(path: String, layer: Layer, code: u8) -> WorkspaceFileChange {
        WorkspaceFileChange {
            path,
            layer,
            change: match code {
                b'A' | b'?' => Kind::Added,
                b'D' => Kind::Deleted,
                _ => Kind::Modified,
            },
            additions: 0,
            deletions: 0,
            availability: Availability::Ready,
            patch: None,
            message: None,
        }
    }
    fn status_entries(bytes: &[u8], scope: &Path) -> Result<(Vec<Entry>, bool)> {
        let mut result = Vec::new();
        let mut truncated = false;
        for record in bytes
            .split(|byte| *byte == 0)
            .filter(|record| !record.is_empty())
        {
            if result.len() >= MAX_ENTRIES {
                truncated = true;
                break;
            }
            let (path, xy, old, index, submodule, conflict) =
                if let Some(path) = record.strip_prefix(b"? ") {
                    (path, &b"??"[..], None, None, false, false)
                } else if record.starts_with(b"1 ") {
                    let fields: Vec<_> = record.splitn(9, |byte| *byte == b' ').collect();
                    if fields.len() != 9 || fields[1].len() != 2 {
                        return Err(invalid("Invalid Git status record"));
                    }
                    (
                        fields[8],
                        fields[1],
                        oid(fields[6])?,
                        oid(fields[7])?,
                        fields[3..6].contains(&&b"160000"[..]),
                        false,
                    )
                } else if record.starts_with(b"u ") {
                    let fields: Vec<_> = record.splitn(11, |byte| *byte == b' ').collect();
                    if fields.len() != 11 {
                        return Err(invalid("Invalid conflict record"));
                    }
                    (fields[10], &b"UU"[..], None, None, false, true)
                } else {
                    return Err(invalid("Unsupported Git status record"));
                };
            let path = Path::new(text(path)?);
            working_file::validate(path)?;
            let display = path
                .strip_prefix(scope)
                .map_err(|_| invalid("Git returned a path outside the workspace"))?;
            let display = display
                .to_str()
                .ok_or_else(|| invalid("Non-UTF-8 workspace path"))?
                .to_owned();
            let mut push = |layer, code, old: Option<String>, new: Option<String>| {
                if result.len() >= MAX_ENTRIES {
                    truncated = true;
                    return;
                }
                let mut value = file(display.clone(), layer, code);
                if conflict {
                    value.availability = Availability::Conflict;
                    value.message = Some("Resolve the file conflict to view a line diff.".into());
                }
                if submodule {
                    value.availability = Availability::Unsupported;
                    value.message =
                        Some("Submodule contents are not included in this preview.".into());
                }
                result.push(Entry {
                    file: value,
                    path: path.to_str().unwrap().into(),
                    old: if submodule { None } else { old },
                    new: if submodule { None } else { new },
                });
            };
            if conflict {
                push(Layer::Conflict, b'M', None, None);
            } else if xy == b"??" {
                push(Layer::Untracked, b'?', None, None);
            } else {
                if xy[0] != b'.' {
                    push(Layer::Staged, xy[0], old, index.clone());
                }
                if xy[1] != b'.' {
                    push(Layer::Unstaged, xy[1], index, None);
                }
            }
        }
        Ok((result, truncated))
    }
    fn command(root: &File, args: &[&str], limit: usize, deadline: Instant) -> Result<Vec<u8>> {
        git_read::checked(git_read::run(root, args, None, limit, deadline)?)
    }
    fn git_directories(root: &File, deadline: Instant) -> Result<Vec<(PathBuf, u64, u64)>> {
        ["--absolute-git-dir", "--git-common-dir"]
            .into_iter()
            .map(|arg| {
                let value = command(
                    root,
                    &["rev-parse", "--path-format=absolute", arg],
                    META,
                    deadline,
                )?;
                let path = PathBuf::from(text(value.strip_suffix(b"\n").unwrap_or(&value))?)
                    .canonicalize()
                    .map_err(|_| invalid("Git directory is unavailable"))?;
                let metadata = std::fs::metadata(&path)
                    .map_err(|_| invalid("Git directory is unavailable"))?;
                Ok((path, metadata.dev(), metadata.ino()))
            })
            .collect()
    }
    fn status(root: &File, scope: &str, deadline: Instant) -> Result<Vec<u8>> {
        let mut args = STATUS.to_vec();
        args.push(scope);
        command(root, &args, META, deadline)
    }
    fn sizes(root: &File, entries: &[Entry], deadline: Instant) -> Result<HashMap<String, u64>> {
        let ids: BTreeSet<_> = entries
            .iter()
            .flat_map(|entry| [&entry.old, &entry.new])
            .flatten()
            .cloned()
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let input = ids
            .into_iter()
            .map(|id| id + "\n")
            .collect::<String>()
            .into_bytes();
        let bytes = git_read::checked(git_read::run(
            root,
            &["cat-file", "--batch-check"],
            Some(input),
            META,
            deadline,
        )?)?;
        let mut result = HashMap::new();
        for line in text(&bytes)?.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.len() != 3 || fields[1] != "blob" {
                return Err(invalid("A Git file object is unavailable"));
            }
            result.insert(
                fields[0].into(),
                fields[2]
                    .parse()
                    .map_err(|_| invalid("Invalid Git file size"))?,
            );
        }
        Ok(result)
    }
    fn mark(value: &mut WorkspaceFileChange, state: Availability, message: &str) {
        value.availability = state;
        value.message = Some(message.into());
        value.patch = None;
    }
    fn patch(entry: &mut Entry, output: ReadOutput) -> Result<()> {
        if output.limited {
            mark(
                &mut entry.file,
                Availability::Large,
                "This diff exceeds the preview limit.",
            );
            return Ok(());
        }
        let data = git_read::checked(output)?;
        let Some(end) = data.iter().position(|byte| *byte == 0) else {
            mark(
                &mut entry.file,
                Availability::Metadata,
                "No line diff for this file metadata change.",
            );
            return Ok(());
        };
        let mut stats = data[..end].splitn(3, |byte| *byte == b'\t');
        let added = stats
            .next()
            .ok_or_else(|| invalid("Invalid Git diff counts"))?;
        let removed = stats
            .next()
            .ok_or_else(|| invalid("Invalid Git diff counts"))?;
        if added == b"-" || removed == b"-" {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary file changed.",
            );
            return Ok(());
        }
        entry.file.additions = text(added)?
            .parse()
            .map_err(|_| invalid("Invalid Git addition count"))?;
        entry.file.deletions = text(removed)?
            .parse()
            .map_err(|_| invalid("Invalid Git deletion count"))?;
        let body = data[end + 1..]
            .strip_prefix(&[0])
            .unwrap_or(&data[end + 1..]);
        if entry.file.additions == 0 && entry.file.deletions == 0 {
            mark(
                &mut entry.file,
                Availability::Metadata,
                "Only file metadata changed.",
            );
            return Ok(());
        }
        if let Ok(body) = std::str::from_utf8(body) {
            entry.file.patch = Some(body.to_owned());
        } else {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary or non-UTF-8 file.",
            );
        }
        Ok(())
    }
    fn untracked(entry: &mut Entry, file: working_file::WorkingFile) -> Result<()> {
        let bytes = file.bytes;
        let Ok(body) = std::str::from_utf8(&bytes) else {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary or non-UTF-8 file.",
            );
            return Ok(());
        };
        if bytes.contains(&0) {
            mark(
                &mut entry.file,
                Availability::Binary,
                "Binary file changed.",
            );
            return Ok(());
        }
        let lines: Vec<_> = body.split_terminator('\n').collect();
        entry.file.additions = lines
            .len()
            .try_into()
            .map_err(|_| invalid("File has too many lines"))?;
        if lines.is_empty() {
            mark(&mut entry.file, Availability::Metadata, "Empty new file.");
            return Ok(());
        }
        let name = entry
            .path
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\t', "\\t")
            .replace('\r', "\\r")
            .replace('\n', "\\n");
        let mut patch = format!(
            "diff --git \"a/{name}\" \"b/{name}\"\nnew file mode {:o}\n--- /dev/null\n+++ \"b/{name}\"\n@@ -0,0 +1,{} @@\n",
            file.mode,
            lines.len()
        );
        for line in lines {
            patch.push('+');
            patch.push_str(line);
            patch.push('\n');
        }
        if !body.ends_with('\n') {
            patch.push_str("\\ No newline at end of file\n");
        }
        entry.file.patch = Some(patch);
        Ok(())
    }

    // Ancestor traversal needs search permission, not directory read permission.
    #[cfg(target_os = "macos")]
    const ANCESTOR_OPEN: libc::c_int = libc::O_SEARCH;
    #[cfg(target_os = "linux")]
    const ANCESTOR_OPEN: libc::c_int = libc::O_PATH;
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    const ANCESTOR_OPEN: libc::c_int = libc::O_RDONLY;

    // Walk each component without following links, including a replaced parent.
    fn open_directory(path: &Path) -> std::io::Result<File> {
        let mut components = path.components().peekable();
        let root_access = if path == Path::new("/") {
            libc::O_RDONLY
        } else {
            ANCESTOR_OPEN
        };
        let mut directory = OpenOptions::new()
            .read(true)
            .custom_flags(root_access | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open("/")?;
        while let Some(component) = components.next() {
            match component {
                Component::RootDir => {}
                Component::Normal(name) => {
                    let name = CString::new(name.as_bytes())
                        .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
                    let access = if components.peek().is_some() {
                        ANCESTOR_OPEN
                    } else {
                        libc::O_RDONLY
                    };
                    // SAFETY: the parent descriptor and name remain valid; successful descriptors are owned by File.
                    let fd = unsafe {
                        libc::openat(
                            directory.as_raw_fd(),
                            name.as_ptr(),
                            access | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                        )
                    };
                    if fd < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    directory = unsafe { File::from_raw_fd(fd) };
                }
                _ => return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput)),
            }
        }
        Ok(directory)
    }

    pub(super) fn read(workspace: &Path, saved_session: bool) -> Result<WorkspaceChangesData> {
        let selected_workspace = workspace;
        let Ok(workspace) = workspace.canonicalize() else {
            return Ok(WorkspaceChangesData::Unavailable {
                message: "Workspace folder is unavailable.".into(),
            });
        };
        if saved_session && workspace != selected_workspace {
            return Ok(WorkspaceChangesData::Unavailable {
                message: "Workspace folder is unavailable.".into(),
            });
        }
        let workspace_fd =
            open_directory(&workspace).map_err(|source| crate::CheckpointError::Io {
                operation: "open workspace".into(),
                source,
            })?;
        let workspace_identity = workspace_fd
            .metadata()
            .map_err(|_| invalid("Workspace is unavailable"))?;
        if !workspace_identity.is_dir() {
            return Err(invalid("Workspace is not a directory"));
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        let discovered = git_read::run(
            &workspace_fd,
            &["rev-parse", "--show-toplevel"],
            None,
            META,
            deadline,
        )?;
        if !discovered.status.success()
            && String::from_utf8_lossy(&discovered.stderr).contains("not a git repository")
        {
            return Ok(WorkspaceChangesData::NoGit);
        }
        let discovered = git_read::checked(discovered)?;
        let root = PathBuf::from(text(discovered.strip_suffix(b"\n").unwrap_or(&discovered))?);
        let root_fd = open_directory(&root).map_err(|source| crate::CheckpointError::Io {
            operation: "open Git worktree".into(),
            source,
        })?;
        let identity = root_fd
            .metadata()
            .map_err(|_| invalid("Git worktree is unavailable"))?;
        let git_identity = git_directories(&root_fd, deadline)?;
        let scope = workspace
            .strip_prefix(&root)
            .map_err(|_| invalid("Git root does not contain the workspace"))?;
        let scope_text = if scope.as_os_str().is_empty() {
            "."
        } else {
            scope
                .to_str()
                .ok_or_else(|| invalid("Non-UTF-8 workspace path"))?
        };
        let filters = git_read::run(
            &root_fd,
            &[
                "config",
                "--null",
                "--get-regexp",
                "^filter\\..*\\.(clean|process)$",
            ],
            None,
            META,
            deadline,
        )?;
        if filters.status.success() {
            let filters = git_read::checked(filters)?;
            if filters.split(|byte| *byte == 0).any(|record| {
                record
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .is_some_and(|pos| !record[pos + 1..].is_empty())
            }) {
                return Ok(WorkspaceChangesData::Unavailable {
                    message:
                        "Git clean/process filters are not supported by this read-only preview."
                            .into(),
                });
            }
        } else if filters.status.code() != Some(1) || filters.limited || !filters.stderr.is_empty()
        {
            git_read::checked(filters)?;
        }
        let before = status(&root_fd, scope_text, deadline)?;
        let (mut entries, truncated) = status_entries(&before, scope)?;
        entries.sort_by(|left, right| left.file.path.cmp(&right.file.path));
        let sizes = sizes(&root_fd, &entries, deadline)?;
        let mut total = 0;
        for entry in &mut entries {
            if entry.file.availability != Availability::Ready {
                continue;
            }
            if total >= TOTAL_BYTES
                || [&entry.old, &entry.new]
                    .into_iter()
                    .flatten()
                    .any(|id| sizes.get(id).is_some_and(|size| *size > FILE_BYTES as u64))
            {
                mark(
                    &mut entry.file,
                    Availability::Large,
                    "Workspace preview limit reached.",
                );
                continue;
            }
            if entry.file.layer == Layer::Untracked {
                match working_file::read(&root_fd, Path::new(&entry.path), FILE_BYTES) {
                    Ok(Some(bytes)) => untracked(entry, bytes)?,
                    Ok(None) => mark(
                        &mut entry.file,
                        Availability::Large,
                        "This file exceeds the preview limit.",
                    ),
                    Err(error) => mark(
                        &mut entry.file,
                        Availability::Unsupported,
                        &error.to_string(),
                    ),
                }
            } else {
                if entry.file.layer == Layer::Unstaged && entry.file.change != Kind::Deleted {
                    match working_file::read(&root_fd, Path::new(&entry.path), FILE_BYTES) {
                        Ok(Some(_)) => {}
                        Ok(None) => {
                            mark(
                                &mut entry.file,
                                Availability::Large,
                                "This file exceeds the preview limit.",
                            );
                            continue;
                        }
                        Err(error) => {
                            mark(
                                &mut entry.file,
                                Availability::Unsupported,
                                &error.to_string(),
                            );
                            continue;
                        }
                    }
                }
                let mut args = vec!["diff"];
                if entry.file.layer == Layer::Staged {
                    args.push("--cached");
                }
                args.extend([
                    "--numstat",
                    "-z",
                    "--patch",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-color",
                    "--no-renames",
                    "--ignore-submodules=dirty",
                    "--",
                    &entry.path,
                ]);
                patch(
                    entry,
                    git_read::run(&root_fd, &args, None, PATCH_BYTES, deadline)?,
                )?;
            }
            if let Some(body) = &entry.file.patch {
                if body.len() > PATCH_BYTES || total + body.len() > TOTAL_BYTES {
                    mark(
                        &mut entry.file,
                        Availability::Large,
                        "Workspace preview limit reached.",
                    );
                } else {
                    total += body.len();
                }
            }
        }
        let after =
            std::fs::metadata(&root).map_err(|_| invalid("Git worktree changed while reading"))?;
        let selected_after = std::fs::metadata(&workspace)
            .map_err(|_| invalid("Workspace folder changed while reading"))?;
        if (identity.dev(), identity.ino()) != (after.dev(), after.ino())
            || (workspace_identity.dev(), workspace_identity.ino())
                != (selected_after.dev(), selected_after.ino())
            || selected_workspace.canonicalize().ok().as_ref() != Some(&workspace)
            || git_directories(&root_fd, deadline)? != git_identity
            || status(&root_fd, scope_text, deadline)? != before
        {
            return Err(crate::CheckpointError::WorkspaceChanged(
                "Workspace changed while reading. Refresh to try again.".into(),
            ));
        }
        Ok(WorkspaceChangesData::Ready {
            files: entries.into_iter().map(|entry| entry.file).collect(),
            truncated,
        })
    }
}
