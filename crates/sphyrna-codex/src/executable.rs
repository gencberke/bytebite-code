use std::path::PathBuf;

#[derive(Clone)]
pub struct ExecutableSearch {
    path: Option<Vec<PathBuf>>,
    home: Option<PathBuf>,
    system: Vec<PathBuf>,
}
impl ExecutableSearch {
    pub fn environment() -> Self {
        Self {
            path: None,
            home: std::env::var_os("HOME").map(PathBuf::from),
            system: vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()],
        }
    }
    pub fn new(path: Vec<PathBuf>, home: Option<PathBuf>, system: Vec<PathBuf>) -> Self {
        Self {
            path: Some(path),
            home,
            system,
        }
    }
    pub(crate) async fn resolve(&self) -> Result<PathBuf, String> {
        let mut paths = match &self.path {
            Some(paths) => paths.clone(),
            None => sphyrna_runtime::provider_path()
                .await
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        };
        if let Some(home) = &self.home {
            paths.extend([".local/bin", ".cargo/bin", "bin"].map(|p| home.join(p)));
        }
        paths.extend(self.system.clone());
        paths.into_iter().map(|p| p.join("codex")).find(|p| p.is_file())
            .ok_or_else(|| "Codex is not available in PATH or supported install locations. Install Codex and retry setup.".to_string())?
            .canonicalize().map_err(|e| format!("Codex install path is unavailable: {e}"))
    }
}
