//! The executable one adapter instance runs: the path its user configured, or
//! the one the search found at the last setup check.
use crate::{ExecutableSearch, ProbeFailure, ProviderExecutable};
use bytebite_code_provider::InspectionError;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
struct Selection {
    generation: u64,
    path: Option<PathBuf>,
}

/// Clones share one selection; [`SelectedExecutable::detached`] does not.
#[derive(Clone)]
pub struct SelectedExecutable {
    /// The adapter's name in check messages: "Claude", whose product is
    /// "Claude Code".
    agent: &'static str,
    cli: &'static ProviderExecutable,
    search: Option<ExecutableSearch>,
    selected: Arc<Mutex<Selection>>,
}

impl SelectedExecutable {
    /// The CLI wherever `search` finds it.
    pub fn installed(
        agent: &'static str,
        cli: &'static ProviderExecutable,
        search: ExecutableSearch,
    ) -> Self {
        Self {
            agent,
            cli,
            search: Some(search),
            selected: Arc::default(),
        }
    }

    /// Exactly the executable at `path`.
    pub fn configured(
        agent: &'static str,
        cli: &'static ProviderExecutable,
        path: PathBuf,
    ) -> Self {
        Self {
            agent,
            cli,
            search: None,
            selected: Arc::new(Mutex::new(Selection {
                generation: 0,
                path: Some(path),
            })),
        }
    }

    /// The same selection now, unaffected by later checks of this one.
    pub fn detached(&self) -> Self {
        Self {
            selected: Arc::new(Mutex::new(self.selected.lock().unwrap().clone())),
            ..self.clone()
        }
    }

    /// The search, unless the user configured the path.
    pub fn search(&self) -> Option<&ExecutableSearch> {
        self.search.as_ref()
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.selected.lock().unwrap().path.clone()
    }

    pub fn select(&self, path: PathBuf) {
        self.selected.lock().unwrap().path = Some(path);
    }

    /// Forget a found path, also for a check still running. A configured one
    /// stays.
    pub fn refresh(&self) {
        if self.search.is_some() {
            let mut selected = self.selected.lock().unwrap();
            selected.generation += 1;
            selected.path = None;
        }
    }

    /// The selected path while its file exists, else the search's.
    pub async fn resolve(&self) -> Result<PathBuf, String> {
        match self.path() {
            Some(path) if path.is_file() => Ok(path),
            Some(path) if self.search.is_none() => Err(self.missing_at(&path)),
            _ => {
                self.search
                    .as_ref()
                    .ok_or_else(|| format!("{} executable is unavailable", self.cli.product))?
                    .resolve(self.cli)
                    .await
            }
        }
    }

    /// Where the CLI is installed, with a found Unix link kept as it is.
    pub async fn locate(&self) -> Option<PathBuf> {
        match &self.search {
            Some(search) => search.locate(self.cli).await.ok(),
            None => self.resolve().await.ok(),
        }
    }

    /// Begin a setup check: the executable to check and the generation to
    /// `confirm` it under.
    pub async fn check(&self) -> Result<(u64, PathBuf), InspectionError> {
        let (generation, path) = {
            let mut selected = self.selected.lock().unwrap();
            selected.generation = selected
                .generation
                .checked_add(1)
                .ok_or_else(|| format!("{} setup generation exhausted", self.agent))?;
            if self.search.is_some() {
                selected.path = None;
            }
            (selected.generation, selected.path.clone())
        };
        let path = match &self.search {
            Some(search) => search.resolve_for_check(self.cli).await?,
            None => match path {
                Some(path) if path.is_file() => path,
                Some(path) => return Err(InspectionError::missing(self.missing_at(&path))),
                None => {
                    return Err(InspectionError::missing(format!(
                        "{} executable unavailable",
                        self.agent
                    )));
                }
            },
        };
        Ok((generation, path))
    }

    /// Select the executable a check passed, unless a newer one began.
    pub fn confirm(&self, generation: u64, path: PathBuf) {
        let mut selected = self.selected.lock().unwrap();
        if selected.generation == generation {
            selected.path = Some(path);
        }
    }

    fn missing_at(&self, path: &Path) -> String {
        let product = self.cli.product;
        format!(
            "{product} is not available at {}. Install {product} or correct the executable path and retry setup.",
            path.display()
        )
    }
}

impl ProbeFailure {
    /// The failure of `agent`'s check, whose stdout was read up to `limit`.
    pub fn check_message(self, agent: &str, limit: &str) -> String {
        match self {
            Self::Start(error) | Self::Read(error) | Self::Cleanup(error) => error,
            Self::Oversized => format!("{agent} check output exceeds {limit}"),
            Self::Launch(error) => format!("{agent} check failed: {error}"),
            Self::TimedOut => format!("{agent} check timed out"),
        }
    }
}
