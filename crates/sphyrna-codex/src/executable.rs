use std::path::PathBuf;

#[derive(Clone)]
pub struct ExecutableSearch {
    path: Vec<PathBuf>,
    home: Option<PathBuf>,
    system: Vec<PathBuf>,
}
impl ExecutableSearch {
    pub fn environment() -> Self {
        Self::new(
            std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
            std::env::var_os("HOME").map(PathBuf::from),
            vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()],
        )
    }
    pub fn new(path: Vec<PathBuf>, home: Option<PathBuf>, system: Vec<PathBuf>) -> Self {
        Self { path, home, system }
    }
    pub(crate) fn resolve(&self) -> Result<PathBuf, String> {
        let mut paths = self.path.clone();
        if let Some(home) = &self.home {
            paths.extend([".local/bin", ".cargo/bin", "bin"].map(|p| home.join(p)));
        }
        paths.extend(self.system.clone());
        paths.into_iter().map(|p| p.join("codex")).find(|p| p.is_file())
            .ok_or_else(|| "Codex is not available in PATH or supported install locations. Install Codex and retry setup.".to_string())?
            .canonicalize().map_err(|e| format!("Codex install path is unavailable: {e}"))
    }
}
