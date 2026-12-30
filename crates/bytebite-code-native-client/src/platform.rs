//! Local desktop operations. Process tables, editor launch details and the
//! login-shell search path stay inside the client.
use bytebite_code_contracts::{EditorOpenRequest, EditorOpenResult, path_spelling};
use bytebite_code_engine::Engine;
use std::path::{Component, Path};

/// Only the document renderer budget is observable. A missing measurement
/// leaves the separate timeout in effect, as on unsupported platforms.
pub fn renderer_over_limit(pid: u32) -> bool {
    bytebite_code_runtime::process_usage::read_owned(&Default::default(), Some(pid))
        .ok()
        .and_then(|pass| pass.readings.into_iter().find(|p| p.pid == pid))
        .is_some_and(|p| p.footprint > 640 * 1024 * 1024)
}

pub(crate) async fn open_editor(
    engine: Engine,
    request: EditorOpenRequest,
) -> Result<EditorOpenResult, String> {
    let search_path = bytebite_code_runtime::provider_path().await;
    let launch = tokio::task::spawn_blocking(move || {
        let (root, preference) = engine.editor_context(&request.session_id)?;
        let path = editor_file(&root, &request.path)?;
        bytebite_code_runtime::editor::prepare(
            &root,
            preference,
            &EditorOpenRequest { path, ..request },
            search_path,
        )
    })
    .await
    .map_err(|error| error.to_string())??;
    launch.run().await
}

fn editor_file(root: &Path, relative: &str) -> Result<String, String> {
    let path = Path::new(relative);
    let unavailable = || "Choose an existing file inside this session’s workspace.".to_string();
    if !root.is_absolute()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        || path.iter().any(|p| p.eq_ignore_ascii_case(".git"))
        || (cfg!(windows) && relative.contains(':'))
    {
        return Err(unavailable());
    }
    let file = path_spelling::canonical(root.join(path)).map_err(|_| unavailable())?;
    if !file.is_file() || !file.starts_with(root) || file != root.join(path) {
        return Err(unavailable());
    }
    file.into_os_string()
        .into_string()
        .map_err(|_| unavailable())
}

#[cfg(test)]
mod tests {
    use super::{Path, editor_file, path_spelling};
    #[test]
    fn editor_launch_keeps_requests_inside_the_session() {
        let tmp = tempfile::tempdir().unwrap();
        let root = path_spelling::canonical(tmp.path()).unwrap();
        let path = root.join("a b.rs");
        std::fs::write(&path, b"").unwrap();
        assert_eq!(Path::new(&editor_file(&root, "a b.rs").unwrap()), path);
        assert!(editor_file(&root, path.to_str().unwrap()).is_err());
        for raw in ["../x", "a/../a b.rs", ".git/config", "missing.rs", ""] {
            assert!(editor_file(&root, raw).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&path, root.join("link")).unwrap();
            assert!(editor_file(&root, "link").is_err());
        }
    }
}
