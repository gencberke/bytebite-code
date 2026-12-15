//! How a package's Node script is started on Windows, decided here only.
//! npm installs such a package's command as a `.cmd` shim that runs
//! `node.exe` on the script, `node.exe` being the one beside the shim, else
//! the first in PATH. An owned process starts the same `node.exe` on the
//! same script itself and never the shim, which only `cmd.exe` can run. The
//! executable search (a provider installed as a script), the owned process
//! start and the install detection (npm, itself such a script) share this
//! rule.
use std::path::{Path, PathBuf};

/// Whether `path` names a script Node runs.
pub(crate) fn is_script(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["js", "cjs", "mjs"]
            .iter()
            .any(|script| extension.eq_ignore_ascii_case(script))
    })
}

/// The `node.exe` an npm shim in `folder` runs: the one beside the shim,
/// else the first in `path`. A PATH entry that is not a full path is
/// skipped, as the executable search skips it.
pub(crate) fn node_for_shim(folder: Option<&Path>, path: &[PathBuf]) -> Option<PathBuf> {
    folder
        .map(|folder| folder.join("node.exe"))
        .into_iter()
        .chain(
            path.iter()
                .filter(|folder| folder.is_absolute())
                .map(|folder| folder.join("node.exe")),
        )
        .find(|candidate| candidate.is_file())
}

/// The `node.exe` that starts `script` as its npm shim would. npm writes a
/// package's shim beside the `node_modules` folder that holds the package,
/// so that folder's parent is where the shim looks first; a script outside
/// any `node_modules` gets the first `node.exe` in `path`.
pub(crate) fn node_for_script(script: &Path, path: &[PathBuf]) -> Option<PathBuf> {
    let shim_folder = script
        .ancestors()
        .skip(1)
        .find(|folder| {
            folder
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("node_modules"))
        })
        .and_then(Path::parent);
    node_for_shim(shim_folder, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
        path.to_path_buf()
    }

    #[test]
    fn a_script_gets_the_node_beside_its_shim_before_the_one_in_path() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("npm prefix");
        let script = file(&prefix.join("node_modules\\@scope\\tool\\bin\\tool.js"));
        let in_path = file(&root.path().join("nodejs\\node.exe"));
        let path = [PathBuf::from("relative"), root.path().join("nodejs")];
        assert_eq!(node_for_script(&script, &path), Some(in_path));
        let beside = file(&prefix.join("node.exe"));
        assert_eq!(node_for_script(&script, &path), Some(beside));
        assert_eq!(node_for_script(&root.path().join("tool.mjs"), &[]), None);
        assert!(is_script(Path::new("C:\\tool\\bin\\tool.CJS")));
        assert!(!is_script(Path::new("C:\\tool\\bin\\tool.exe")));
    }
}
