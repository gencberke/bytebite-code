//! Only an explicit request starts a harness. The engine selects the profile and
//! a non-project working directory and checks the reviewed row again before mutation.
use super::{Engine, ExtensionKind, Inventory, OpenWorkspace, STALE, WRITING};
use crate::{AdmissionFences, StoreRuntimeRegistry};
use bytebite_code_contracts::{
    MarketPlugin, MarketProfile, MarketplaceRequest, PluginAction, PluginMarket,
};
use bytebite_code_provider::{Provider, marketplace};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;

const DIRECTORY: &str = "Marketplace commands need a temporary folder outside your projects.";

fn isolated<'a>(
    base: &Path,
    projects: impl Iterator<Item = &'a Path>,
) -> Result<tempfile::TempDir, &'static str> {
    let inside_project = projects
        .into_iter()
        .any(|p| base.starts_with(p) || p.canonicalize().is_ok_and(|root| base.starts_with(root)));
    const MARKERS: &[&str] = &[
        ".git",
        ".hg",
        ".claude",
        ".mcp.json",
        ".agents",
        ".codex",
        ".opencode",
        "opencode.json",
        "opencode.jsonc",
        "package.json",
    ];
    let inherits_config = base.ancestors().any(|parent| {
        MARKERS
            .iter()
            .any(|name| match parent.join(name).symlink_metadata() {
                Ok(_) => true,
                Err(error) => error.kind() != std::io::ErrorKind::NotFound,
            })
    });
    if inside_project || inherits_config {
        return Err(DIRECTORY);
    }
    tempfile::Builder::new()
        .prefix("bytebite-plugins-")
        .tempdir_in(base)
        .map_err(|_| DIRECTORY)
}

impl Inventory {
    pub(super) fn market(&self, instance: &str) -> Option<MarketProfile> {
        if !super::CAN_EDIT {
            return None;
        }
        let provider = self.providers.get(instance)?;
        let market = provider.plugin_market()?;
        let home = provider.extension_home().filter(|p| p.is_absolute())?;
        let identity = if home.try_exists().ok()? {
            Some(OpenWorkspace::open(&home).ok()?.identity().ok()?)
        } else {
            None
        };
        let revision = self.providers.binding_revision(instance);
        let key = format!("{instance}|{market:?}|{home:?}|{identity:?}|{revision:?}");
        Some(MarketProfile {
            instance: instance.to_owned(),
            market,
            binding: format!("{:x}", Sha256::digest(key)),
        })
    }
}

impl Engine {
    async fn market_binding(
        &self,
        request: &MarketplaceRequest,
    ) -> Result<(MarketProfile, Arc<dyn Provider>), String> {
        let context = self.extension_context()?;
        let instance = request.instance.clone();
        let revision = context
            .providers
            .binding_revision(&instance)
            .map(str::to_owned);
        let (profile, provider) = tokio::task::spawn_blocking(move || {
            Some((
                context.market(&instance)?,
                context.providers.get(&instance)?,
            ))
        })
        .await
        .map_err(|_| STALE)?
        .ok_or(STALE)?;
        let state = self.0.lock_state()?;
        if profile.binding != request.binding
            || state.closing
            || state.providers.binding_revision(&profile.instance) != revision.as_deref()
        {
            return Err(STALE.into());
        }
        Ok((profile, provider))
    }

    async fn package_plugins(&self, instance: &str) -> Result<Vec<MarketPlugin>, String> {
        // The OpenCode CLI's list is human-readable and can initialize plugins.
        // Read its profile declarations instead. Never update a project as a user package.
        let engine = self.clone();
        let profile = instance.to_owned();
        let inventory = tokio::task::spawn_blocking(move || engine.inventory_for(Some(&profile)))
            .await
            .map_err(|_| STALE)??;
        let mut rows = vec![];
        for file in inventory.files {
            if file.project_id.is_some() || !file.instances.iter().any(|i| i == instance) {
                continue;
            }
            for entry in file.entries {
                if entry.kind != ExtensionKind::Plugin || !marketplace::package(&entry.name) {
                    continue;
                }
                rows.push(MarketPlugin {
                    selector: entry.name,
                    version: entry.version,
                    origin: file.source.clone(),
                    revision: file.revision.clone(),
                    installed: true,
                    actions: if file.writer.is_some() {
                        vec![PluginAction::Update]
                    } else {
                        Vec::new()
                    },
                });
            }
        }
        Ok(rows)
    }

    pub async fn plugin_marketplace(
        &self,
        request: MarketplaceRequest,
    ) -> Result<Vec<MarketPlugin>, String> {
        // Keep concurrent CLI launches and native writes from racing. No lock
        // on the application state is held while a process or disk read runs.
        let _guard = WRITING
            .try_lock()
            .map_err(|_| "Another extension operation is in progress.")?;
        let (profile, provider) = self.market_binding(&request).await?;
        let mut registry =
            StoreRuntimeRegistry::new(Arc::downgrade(&self.0), request.instance.clone());
        let projects = {
            let state = self.0.lock_state()?;
            registry.plugin_fences = Some((
                AdmissionFences::capture(&state, &request.instance),
                provider.clone(),
            ));
            registry.require_start(&state)?;
            state.ordered_projects()
        };
        let registry = Arc::new(registry);
        let change = request.change.as_ref();
        if profile.market == PluginMarket::OpenCode && change.is_none() {
            return self.package_plugins(&profile.instance).await;
        }
        let directory = tokio::task::spawn_blocking(move || {
            let base = std::env::temp_dir().canonicalize().map_err(|_| DIRECTORY)?;
            isolated(&base, projects.iter().map(|p| Path::new(&p.root)))
        })
        .await
        .map_err(|_| DIRECTORY)??;
        if !change.is_some_and(|c| marketplace::direct(profile.market, c)) {
            let items = if profile.market == PluginMarket::OpenCode {
                self.package_plugins(&profile.instance).await?
            } else {
                provider
                    .plugin_command(directory.path(), None, registry.clone())
                    .await?
            };
            let Some(change) = change else {
                return Ok(items);
            };
            let mut matches = items.iter().filter(|v| v.selector == change.selector);
            let selected = matches.next().ok_or(marketplace::STALE)?;
            if matches.next().is_some()
                || Some(&selected.revision) != change.revision.as_ref()
                || !selected.actions.contains(&change.action)
            {
                return Err(marketplace::STALE.into());
            }
        }
        let (_, current) = self.market_binding(&request).await?;
        if !Arc::ptr_eq(&current, &provider) {
            return Err(STALE.into());
        }
        let result = provider
            .plugin_command(directory.path(), change, registry)
            .await;
        let mut state = self.0.lock_state()?;
        self.forget_command_catalogs(&mut state, &request.instance);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marketplace_directory_cannot_inherit_project_configuration() {
        let parent = tempfile::tempdir().unwrap();
        let base = parent.path().canonicalize().unwrap();
        let temp = base.join("tmp");
        std::fs::create_dir(&temp).unwrap();
        assert!(isolated(&temp, std::iter::once(base.as_path())).is_err());
        std::fs::write(base.join(".git"), "worktree").unwrap();
        assert!(isolated(&temp, std::iter::empty()).is_err());
    }
}
