//! The spelling of a path this app stores, shows and passes on (platform
//! seam 10, "Path spelling and display"). Every path the app resolves goes
//! through [`canonical`], so a stored path, a path compared with it and a path
//! handed to a provider or tool are spelled alike.
//!
//! On Unix this is `canonicalize`. On Windows `canonicalize` gives the
//! verbatim spelling (`\\?\C:\…`, `\\?\UNC\server\share\…`), which many
//! programs cannot take as their own path and which does not compare equal
//! with the plain spelling (`C:\…`) a provider reports; the app uses the
//! plain spelling wherever it names the same file.
use std::{
    io,
    path::{Path, PathBuf},
};

/// The canonical path of `path` in the spelling the app stores, shows and
/// passes on: links and `.`/`..` resolved and every name spelled as on disk.
/// A path that does not exist is an error, as with `canonicalize`.
pub fn canonical(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain)
}

/// `path` in the plain spelling when it is in the verbatim one and the plain
/// spelling names the same file, that is when it canonicalizes back to the
/// same verbatim path. A name Win32 would alter, such as one ending in a dot
/// or a space, keeps the verbatim form; so does a path that cannot be
/// resolved, since nothing shows that its plain spelling names it. A path
/// longer than the classic 260-character limit gets the plain spelling too,
/// because Rust's own file calls add the verbatim prefix to a long path
/// before Win32 sees it: a program without long-path support then fails to
/// open it at its first use, as it would have with that path anywhere else.
/// Any other path is returned as it is, and on Unix every path is.
pub fn plain(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        windows::plain(path)
    }
    #[cfg(not(windows))]
    {
        path
    }
}

/// How a `path` a provider or tool reports is shown and stored beside
/// `folder`, usually the Session's workspace: the part inside `folder` when
/// the path lies in it, otherwise the whole path. On Windows the comparison
/// ignores letter case and the verbatim prefix, as the file system does, the
/// part inside is joined with `/` as on macOS, and a whole path is given in
/// the plain spelling.
pub fn shown(path: &str, folder: &Path) -> String {
    #[cfg(windows)]
    {
        windows::shown(path, folder)
    }
    #[cfg(not(windows))]
    {
        match Path::new(path).strip_prefix(folder) {
            Ok(inside) if !inside.as_os_str().is_empty() => inside.display().to_string(),
            _ => path.to_owned(),
        }
    }
}

/// Whether `left` and `right` spell the same path lexically. On Windows this
/// compares names case-insensitively and treats a plain prefix as equal to its
/// verbatim prefix unless a component ends in a dot or space (which Win32
/// alters in the plain spelling).
pub fn same_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    #[cfg(windows)]
    {
        windows::same_path(left, right)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        ffi::OsStr,
        path::{Component, Path, PathBuf, Prefix},
    };

    pub(super) fn plain(verbatim: PathBuf) -> PathBuf {
        match plain_spelling(&verbatim) {
            Some(plain) if std::fs::canonicalize(&plain).is_ok_and(|again| again == verbatim) => {
                plain
            }
            _ => verbatim,
        }
    }

    /// The plain spelling of a verbatim drive or share path, read from its
    /// text alone; `None` for any other path.
    pub(super) fn plain_spelling(verbatim: &Path) -> Option<PathBuf> {
        let text = verbatim.to_str()?;
        if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
            Some(PathBuf::from(format!(r"\\{share}")))
        } else {
            text.strip_prefix(r"\\?\")
                .filter(|drive| drive.as_bytes().get(1) == Some(&b':'))
                .map(PathBuf::from)
        }
    }

    pub(super) fn shown(path: &str, folder: &Path) -> String {
        match within(Path::new(path), folder) {
            Some(inside) if !inside.as_os_str().is_empty() => inside
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
            _ => plain(PathBuf::from(path)).to_string_lossy().into_owned(),
        }
    }

    /// The rest of `path` after `folder`, compared as Windows compares
    /// names: without letter case, and with a verbatim prefix equal to the
    /// plain one it spells.
    pub(super) fn within<'a>(path: &'a Path, folder: &Path) -> Option<&'a Path> {
        if folder.as_os_str().is_empty() {
            return None;
        }
        let mut rest = path.components();
        for wanted in folder.components() {
            if !same_component(rest.next()?, wanted) {
                return None;
            }
        }
        Some(rest.as_path())
    }

    fn is_verbatim(path: &Path) -> bool {
        matches!(
            path.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(
                    prefix.kind(),
                    Prefix::Verbatim(_) | Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(_, _)
                )
        )
    }

    fn has_win32_altered_name(path: &Path) -> bool {
        path.components().any(|part| match part {
            Component::Normal(name) => name
                .to_str()
                .is_some_and(|text| text.ends_with('.') || text.ends_with(' ')),
            _ => false,
        })
    }

    pub(super) fn same_path(left: &Path, right: &Path) -> bool {
        if is_verbatim(left) != is_verbatim(right)
            && (has_win32_altered_name(left) || has_win32_altered_name(right))
        {
            return false;
        }
        within(left, right).is_some_and(|rest| rest.as_os_str().is_empty())
    }

    fn same_component(left: Component<'_>, right: Component<'_>) -> bool {
        match (left, right) {
            (Component::Prefix(left), Component::Prefix(right)) => {
                match (left.kind(), right.kind()) {
                    (
                        Prefix::Disk(left) | Prefix::VerbatimDisk(left),
                        Prefix::Disk(right) | Prefix::VerbatimDisk(right),
                    ) => left.eq_ignore_ascii_case(&right),
                    (
                        Prefix::UNC(left_server, left_share)
                        | Prefix::VerbatimUNC(left_server, left_share),
                        Prefix::UNC(right_server, right_share)
                        | Prefix::VerbatimUNC(right_server, right_share),
                    ) => same_name(left_server, right_server) && same_name(left_share, right_share),
                    _ => same_name(left.as_os_str(), right.as_os_str()),
                }
            }
            (Component::Normal(left), Component::Normal(right)) => same_name(left, right),
            (left, right) => left == right,
        }
    }

    /// Names equal without letter case, a character at a time as NTFS
    /// compares them (a character whose capital is several characters, such
    /// as `ß`, is compared as it is).
    fn same_name(left: &OsStr, right: &OsStr) -> bool {
        let (Some(left), Some(right)) = (left.to_str(), right.to_str()) else {
            return left.eq_ignore_ascii_case(right);
        };
        let capital = |character: char| {
            let mut capitals = character.to_uppercase();
            match (capitals.next(), capitals.next()) {
                (Some(capital), None) => capital,
                _ => character,
            }
        };
        left.chars().map(capital).eq(right.chars().map(capital))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the system's temporary folder, removed on drop.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "bytebite-code-path-spelling-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let folder = Folder::new("missing");
        let error = canonical(folder.0.join("absent")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn the_canonical_path_names_the_same_folder_and_is_its_own_canonical_path() {
        let folder = Folder::new("same");
        let resolved = canonical(&folder.0).unwrap();
        assert!(resolved.is_absolute());
        assert_eq!(canonical(&resolved).unwrap(), resolved);
        std::fs::write(resolved.join("marker"), b"").unwrap();
        assert!(folder.0.join("marker").is_file());
    }

    #[test]
    fn a_path_inside_the_folder_is_shown_relative_and_any_other_whole() {
        let folder = Folder::new("shown");
        let root = canonical(&folder.0).unwrap();
        let inside = root.join("src").join("main.rs");
        assert_eq!(shown(inside.to_str().unwrap(), &root), "src/main.rs");
        assert_eq!(shown("src/main.rs", &root), "src/main.rs");
        let outside = root.parent().unwrap().join("elsewhere.rs");
        let outside = outside.to_str().unwrap();
        assert_eq!(shown(outside, &root), outside);
        let itself = root.to_str().unwrap();
        assert_eq!(shown(itself, &root), itself);
    }

    #[cfg(windows)]
    mod windows {
        use super::*;

        fn verbatim(path: &Path) -> bool {
            path.as_os_str()
                .to_str()
                .is_some_and(|text| text.starts_with(r"\\?\"))
        }

        #[test]
        fn a_drive_path_is_canonical_in_its_plain_spelling() {
            let folder = Folder::new("drive");
            assert!(verbatim(&std::fs::canonicalize(&folder.0).unwrap()));
            let resolved = canonical(&folder.0).unwrap();
            assert!(!verbatim(&resolved), "{}", resolved.display());
            assert_eq!(resolved.as_os_str().to_str().unwrap().as_bytes()[1], b':');
            assert_eq!(
                std::fs::canonicalize(&resolved).unwrap(),
                std::fs::canonicalize(&folder.0).unwrap()
            );
        }

        #[test]
        fn a_differently_cased_or_short_name_resolves_to_the_spelling_on_disk() {
            let folder = Folder::new("Spelling");
            let named = canonical(&folder.0).unwrap().join("A Long Folder Name");
            std::fs::create_dir(&named).unwrap();
            let upper = PathBuf::from(named.to_str().unwrap().to_uppercase());
            assert_eq!(canonical(&upper).unwrap(), named);
            // The 8.3 alias exists only where the volume makes short names.
            let short = named.parent().unwrap().join("ALONGF~1");
            if short.is_dir() {
                assert_eq!(canonical(&short).unwrap(), named);
            }
        }

        #[test]
        fn a_name_win32_would_alter_keeps_its_verbatim_spelling() {
            let folder = Folder::new("dotted");
            let root = canonical(&folder.0).unwrap();
            // Win32 drops a trailing dot, so the plain spelling names another file.
            let dotted = PathBuf::from(format!(r"\\?\{}\name.", root.display()));
            std::fs::write(&dotted, b"").unwrap();
            let kept = canonical(&dotted).unwrap();
            assert!(verbatim(&kept), "{}", kept.display());
            assert!(kept.ends_with("name."));
        }

        /// No share can be counted on here, so the share shapes are read
        /// from their text: the plain spelling a verbatim path would get, and
        /// a reported share path matched against a verbatim share folder.
        #[test]
        fn a_share_path_is_spelled_and_matched_as_a_share() {
            let spelling = |text: &str| super::super::windows::plain_spelling(Path::new(text));
            assert_eq!(
                spelling(r"\\?\UNC\server\share\folder\file.txt"),
                Some(PathBuf::from(r"\\server\share\folder\file.txt"))
            );
            assert_eq!(
                spelling(r"\\?\C:\folder"),
                Some(PathBuf::from(r"C:\folder"))
            );
            for other in [
                r"\\?\Volume{0b1f7c4e-0000-0000-0000-100000000000}\folder",
                r"\\.\pipe\name",
                r"\\server\share\folder",
                r"C:\folder",
            ] {
                assert_eq!(spelling(other), None, "{other}");
            }
            let folder = Path::new(r"\\?\UNC\Server\Share\work");
            assert_eq!(
                shown(r"\\server\SHARE\Work\src\main.rs", folder),
                "src/main.rs"
            );
            assert_eq!(
                shown(
                    r"\\server\share\workspace\main.rs",
                    Path::new(r"\\server\share\work")
                ),
                r"\\server\share\workspace\main.rs"
            );
        }

        #[test]
        fn a_reported_path_matches_the_folder_in_any_case_spelling_and_separator() {
            let folder = Folder::new("Reported");
            let root = canonical(&folder.0).unwrap();
            let text = root.to_str().unwrap();
            for reported in [
                format!(r"{text}\src\main.rs"),
                format!("{}/src/main.rs", text.replace('\\', "/")),
                format!(r"{}\src\main.rs", text.to_lowercase()),
                format!(r"{}\src\main.rs", text.to_uppercase()),
                format!(r"\\?\{text}\src\main.rs"),
            ] {
                assert_eq!(shown(&reported, &root), "src/main.rs", "{reported}");
            }
            let verbatim_root = std::fs::canonicalize(&folder.0).unwrap();
            assert_eq!(
                shown(&format!(r"{text}\src\main.rs"), &verbatim_root),
                "src/main.rs"
            );
        }

        #[test]
        fn a_path_beside_no_folder_is_shown_whole() {
            assert_eq!(shown(r"C:\x\y.txt", Path::new("")), r"C:\x\y.txt");
        }

        #[test]
        fn a_reported_path_outside_the_folder_is_shown_whole_in_plain_spelling() {
            let folder = Folder::new("outside");
            let root = canonical(&folder.0).unwrap();
            let sibling = root.with_file_name(format!(
                "{}-sibling",
                root.file_name().unwrap().to_str().unwrap()
            ));
            std::fs::create_dir(&sibling).unwrap();
            let _sibling = Folder(sibling.clone());
            let file = sibling.join("notes.txt");
            std::fs::write(&file, b"").unwrap();
            let plain_text = file.to_str().unwrap();
            assert_eq!(shown(plain_text, &root), plain_text);
            let verbatim_text = format!(r"\\?\{plain_text}");
            assert_eq!(shown(&verbatim_text, &root), plain_text);
        }
    }
}
