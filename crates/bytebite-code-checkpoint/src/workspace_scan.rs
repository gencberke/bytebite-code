//! Select the untracked entries of a worktree, without following a link or
//! walking an ignored folder.
//!
//! Every folder on the way to a tracked file is already listed when paths are
//! resolved, so those listings are used again and Git is asked only which
//! untracked entries its ignore rules leave out. The result is that of
//! `git ls-files --others`, except that Git silently omits special files
//! and enters nothing below a nested repository; both fail here instead.
use crate::{
    CheckpointError, GitRepository, IgnoredFiles, Result, git_process,
    path_spelling::{Listed, PathSpellings},
    turn_budget,
};
use rustix::fs::FileType;
use std::{
    collections::BTreeSet,
    ops::Bound,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

#[cfg(target_os = "macos")]
pub(crate) mod precomposed;

/// The deepest folder entered within a Turn's budget.
const DEPTH: usize = 64;
/// The largest input of one ignore query. Git repeats excluded paths in its
/// answer, which has a limit of its own.
const IGNORE_BYTES: usize = 2 * 1024 * 1024;

/// An untracked entry, or a special file in place of a tracked one.
struct Candidate {
    path: PathBuf,
    kind: FileType,
    tracked: bool,
    /// The path as `git check-ignore` is asked about it and answers: a leading
    /// ./ makes one beginning with ':' literal. Git looks at the entry to see
    /// a folder; a trailing slash would make `folder/*` match the folder too.
    query: Vec<u8>,
}

fn holds_tracked(tracked: &BTreeSet<&[u8]>, folder: &Path) -> bool {
    let mut prefix = folder.as_os_str().as_bytes().to_vec();
    prefix.push(b'/');
    tracked
        .range::<[u8], _>((Bound::Included(prefix.as_slice()), Bound::Unbounded))
        .next()
        .is_some_and(|candidate| candidate.starts_with(&prefix))
}

/// The entries of `folder` without the worktree's own Git marker.
fn entries(spellings: &mut PathSpellings<'_>, folder: &Path) -> Result<Vec<Listed>> {
    if turn_budget::active() && folder.components().count() > DEPTH {
        return Err(turn_budget::limit("directory depth"));
    }
    let mut listed = spellings.children(folder)?;
    // Ask the file system for `.git` rather than folding names ourselves: a
    // differently spelled entry is an alias only on file systems that say so.
    let may_answer = |listed: &Listed| {
        let name = listed.name.as_bytes();
        name.eq_ignore_ascii_case(b".git") || !name.is_ascii()
    };
    if !listed.iter().any(may_answer) {
        return Ok(listed);
    }
    let Some(marker) = spellings.answers_to(folder, c".git")? else {
        return Ok(listed);
    };
    if !folder.as_os_str().is_empty() {
        return Err(CheckpointError::Unsupported(format!(
            "Cannot capture a nested Git repository: {}",
            folder.display()
        )));
    }
    let mut own = None;
    for (position, entry) in listed.iter().enumerate() {
        let name = entry.name.as_bytes();
        if name == b".git"
            || (name.eq_ignore_ascii_case(b".git")
                && spellings.answers_to(folder, &c_name(name))? == Some(marker))
        {
            own = Some(position);
        }
    }
    if let Some(own) = own {
        listed.remove(own);
    }
    Ok(listed)
}

fn c_name(name: &[u8]) -> std::ffi::CString {
    std::ffi::CString::new(name).expect("a listed name has no NUL")
}

/// The untracked files and links a checkpoint selects, in their spelling on
/// disk, each followed by a NUL. `tracked` holds the tracked paths likewise.
pub(crate) fn untracked(
    repository: &GitRepository,
    index: &Path,
    ignored: IgnoredFiles,
    tracked: &BTreeSet<&[u8]>,
    spellings: &mut PathSpellings<'_>,
) -> Result<Vec<u8>> {
    repository.identity.verify()?;
    let mut selected = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while !folders.is_empty() {
        // A folder holding tracked files is entered whatever the ignore rules
        // say, and Git applies the rules for a path's parents to the path. So
        // one question covers all untracked entries below such folders.
        let mut candidates = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in entries(spellings, &folder)? {
                let path = folder.join(&entry.name);
                let exact = tracked.contains(path.as_os_str().as_bytes());
                match entry.kind {
                    FileType::Directory if holds_tracked(tracked, &path) => folders.push(path),
                    // A tracked file is read as itself.
                    FileType::RegularFile | FileType::Symlink if exact => {}
                    kind => candidates.push(Candidate {
                        query: [b"./", path.as_os_str().as_bytes()].concat(),
                        path,
                        kind,
                        tracked: exact && kind != FileType::Directory,
                    }),
                }
            }
        }
        let excluded = match ignored {
            IgnoredFiles::RespectGitExcludes => {
                #[cfg(target_os = "macos")]
                precomposed::compose(repository, &mut candidates)?;
                excluded(repository, index, &candidates)?
            }
            IgnoredFiles::Include => BTreeSet::new(),
        };
        for candidate in candidates {
            if !candidate.tracked && excluded.contains(&candidate.query) {
                continue;
            }
            match candidate.kind {
                FileType::Directory => folders.push(candidate.path),
                FileType::RegularFile | FileType::Symlink => {
                    selected.extend_from_slice(candidate.path.as_os_str().as_bytes());
                    selected.push(0);
                }
                _ => {
                    return Err(CheckpointError::Unsupported(format!(
                        "Cannot capture non-file workspace entry {}",
                        candidate.path.display()
                    )));
                }
            }
        }
    }
    repository.identity.verify()?;
    Ok(selected)
}

/// The queries of `candidates` that Git's ignore rules exclude.
fn excluded(
    repository: &GitRepository,
    index: &Path,
    candidates: &[Candidate],
) -> Result<BTreeSet<Vec<u8>>> {
    let mut excluded = BTreeSet::new();
    let mut input = Vec::new();
    for candidate in candidates.iter().filter(|candidate| !candidate.tracked) {
        input.extend_from_slice(&candidate.query);
        input.push(0);
        if input.len() > IGNORE_BYTES {
            let input = std::mem::take(&mut input);
            excluded.extend(git_process::ignored_paths(repository, index, input)?);
        }
    }
    if !input.is_empty() {
        excluded.extend(git_process::ignored_paths(repository, index, input)?);
    }
    Ok(excluded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink, process::Command};

    fn git(root: &Path, args: &[&str]) -> Vec<u8> {
        let output = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        output.stdout
    }

    fn sorted(listing: &[u8]) -> Vec<String> {
        let mut paths: Vec<_> = listing
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8(path.to_vec()).unwrap())
            .collect();
        paths.sort();
        paths
    }

    fn found(root: &Path, ignored: IgnoredFiles) -> Vec<String> {
        let repository = GitRepository::discover(root).unwrap().unwrap();
        let tracked = git(root, &["ls-files", "-z"]);
        let mut spellings = PathSpellings::new(&repository);
        let physical: Vec<_> = tracked
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| spellings.resolve(path).unwrap().0)
            .collect();
        let listing = untracked(
            &repository,
            &root.join(".git/index"),
            ignored,
            &physical.iter().map(Vec::as_slice).collect(),
            &mut spellings,
        )
        .unwrap();
        sorted(&listing)
    }

    /// Git's own listing is the reference for the ignore rules.
    #[test]
    fn untracked_entries_are_those_git_lists() {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        git(&root, &["init", "--quiet"]);
        for path in [
            "src/tracked",
            "src/new",
            "src/deep/new.log",
            "src/deep/keep.log",
            "src/deep/other",
            "ignored/tracked",
            "ignored/hidden",
            "ignored/sub/hidden",
            "ignored/sub/tracked",
            "fresh/a/b/file",
            "fresh/a/target/out",
            "fresh/.gitignore",
            "fresh/a/local",
            "node_modules/package/index",
            ":(top)colon",
            "excluded",
            "partly/kept",
            "partly/dropped",
            "was-a-file",
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        fs::write(
            root.join(".gitignore"),
            "*.log\n!keep.log\nignored/\ntarget/\nnode_modules/\npartly/*\n!partly/kept\nlinked/\n",
        )
        .unwrap();
        fs::write(root.join("fresh/.gitignore"), "local\n").unwrap();
        fs::write(root.join(".git/info/exclude"), "excluded\n").unwrap();
        // A folder rule does not match a link to a folder.
        symlink("src", root.join("linked")).unwrap();
        git(
            &root,
            &[
                "add",
                "-f",
                "src/tracked",
                "ignored/tracked",
                "ignored/sub/tracked",
                "was-a-file",
            ],
        );
        fs::remove_file(root.join("was-a-file")).unwrap();
        fs::create_dir(root.join("was-a-file")).unwrap();
        fs::write(root.join("was-a-file/inside"), "x").unwrap();

        for (ignored, standard) in [
            (IgnoredFiles::RespectGitExcludes, Some("--exclude-standard")),
            (IgnoredFiles::Include, None),
        ] {
            let mut args = vec!["ls-files", "--others", "-z"];
            args.extend(standard);
            let listed = sorted(&git(&root, &args));
            assert!(listed.len() > 5);
            assert_eq!(found(&root, ignored), listed);
        }
    }

    /// Git on macOS composes the names it lists before matching ignore rules,
    /// unless its setting is off. The names here are decomposed on disk; the
    /// rules are composed, except the last.
    #[cfg(target_os = "macos")]
    #[test]
    fn decomposed_names_match_ignore_rules_as_git_matches_them() {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        git(&root, &["init", "--quiet"]);
        for path in [
            "c\u{327}\u{131}kt\u{131}/deep/out",
            "gu\u{308}nlu\u{308}k.txt",
            "cafe\u{301}",
            "u\u{308}st/tracked",
            "u\u{308}st/build/out",
            "u\u{308}st/kept",
            "\u{1f600}e\u{301}",
            "o\u{308}zel",
            "plain",
        ] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        fs::write(
            root.join(".gitignore"),
            "\u{e7}\u{131}kt\u{131}/\ng\u{fc}nl\u{fc}k.txt\ncaf\u{e9}\n/\u{fc}st/build/\n\u{1f600}\u{e9}\no\u{308}zel\n",
        )
        .unwrap();
        git(&root, &["add", "-f", "u\u{308}st/tracked"]);
        for setting in ["true", "false"] {
            git(&root, &["config", "core.precomposeunicode", setting]);
            let listed = git(&root, &["ls-files", "--others", "--exclude-standard", "-z"]);
            // Git lists composed names, and with the setting off it does not
            // know the tracked file it saved under one. The walk keeps the
            // names on disk.
            let mut listed = String::from_utf8(listed).unwrap();
            for (composed, on_disk) in [
                ("\u{fc}", "u\u{308}"),
                ("\u{f6}", "o\u{308}"),
                ("\u{e9}", "e\u{301}"),
            ] {
                listed = listed.replace(composed, on_disk);
            }
            let mut listed = sorted(listed.as_bytes());
            listed.retain(|path| path != "u\u{308}st/tracked");
            assert_eq!(
                found(&root, IgnoredFiles::RespectGitExcludes),
                listed,
                "{setting}"
            );
        }
    }
}
