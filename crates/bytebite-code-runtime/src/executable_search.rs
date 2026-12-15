use std::path::PathBuf;

/// One provider CLI as the executable search looks for it.
pub struct ProviderExecutable {
    /// File name of the CLI inside each searched folder.
    pub binary: &'static str,
    /// Product name used in setup messages.
    pub product: &'static str,
    /// Folders under the home folder this provider installs into, in search order.
    pub home_folders: &'static [&'static str],
    /// Whether a failed search names every folder it looked in.
    pub names_searched_folders: bool,
}

/// Where to look for a provider CLI: PATH (or the login shell's provider PATH),
/// then the provider's home folders, then system folders.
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
    /// The first existing, canonical `executable.binary` in search order.
    pub async fn resolve(&self, executable: &ProviderExecutable) -> Result<PathBuf, String> {
        tokio::fs::canonicalize(self.locate(executable).await?)
            .await
            .map_err(|e| format!("{} install path is unavailable: {e}", executable.product))
    }

    /// Maintenance needs the selected link as well as its current release, so
    /// it can distinguish an updatable installation from a fixed version.
    pub async fn locate(&self, executable: &ProviderExecutable) -> Result<PathBuf, String> {
        let mut paths = match &self.path {
            Some(paths) => paths.clone(),
            None => crate::provider_path()
                .await
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        };
        if let Some(home) = &self.home {
            paths.extend(executable.home_folders.iter().map(|p| home.join(p)));
        }
        paths.extend(self.system.clone());
        let mut searched: Vec<PathBuf> = Vec::new();
        for path in paths {
            if !searched.contains(&path) {
                searched.push(path);
            }
        }
        let product = executable.product;
        let binary = executable.binary;
        let names_searched_folders = executable.names_searched_folders;
        tokio::task::spawn_blocking(move || {
            searched
                .iter()
                .map(|p| p.join(binary))
                .find(|p| p.is_file())
                .ok_or_else(|| {
                    let missing = format!(
                        "{product} is not available in PATH or supported install locations. \
                     Install {product} and retry setup."
                    );
                    if !names_searched_folders {
                        return missing;
                    }
                    let searched = searched
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{missing} Searched: {searched}.")
                })
        })
        .await
        .map_err(|error| format!("{product} install search failed: {error}"))?
    }
}
