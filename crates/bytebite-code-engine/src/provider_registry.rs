use bytebite_code_contracts::{ProviderCheck, ProviderProfile, RemovedProvider};
use bytebite_code_provider::{Provider, ProviderDescriptor};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

type NamedFactory = Arc<dyn Fn(&ProviderProfile) -> Arc<dyn Provider> + Send + Sync>;

/// Built-in instance IDs belong to the host. Named Sessions retain an immutable
/// binding ID even when the managed profile is edited or removed.
#[derive(Clone)]
pub struct ProviderRegistry {
    primary: String,
    instances: BTreeMap<String, Arc<dyn Provider>>,
    /// Built-in instances the user removed. They stay registered so that work they
    /// left behind can be reaped and so that restoring one keeps its identity.
    removed: BTreeSet<String>,
    named: BTreeMap<String, Arc<dyn Provider>>,
    factory: Option<NamedFactory>,
    pub(super) history_revisions: BTreeMap<String, String>,
    pub(crate) active_profiles: Vec<ProviderProfile>,
    pub(crate) retired_profiles: Vec<ProviderProfile>,
}

impl ProviderRegistry {
    pub fn new(primary: impl Into<String>, provider: Arc<dyn Provider>) -> Result<Self, String> {
        let primary = primary.into();
        if primary.trim().is_empty() {
            return Err("Provider instance id must not be empty".into());
        }
        let mut instances = BTreeMap::new();
        instances.insert(primary.clone(), provider);
        Ok(Self {
            primary,
            instances,
            removed: BTreeSet::new(),
            named: BTreeMap::new(),
            factory: None,
            history_revisions: BTreeMap::new(),
            active_profiles: vec![],
            retired_profiles: vec![],
        })
    }

    /// The factory constructs the adapter for a validated profile. Construction
    /// is synchronous and performs no provider I/O.
    pub fn with_named_provider_factory(
        mut self,
        factory: impl Fn(&ProviderProfile) -> Arc<dyn Provider> + Send + Sync + 'static,
    ) -> Self {
        self.factory = Some(Arc::new(factory));
        self
    }

    pub fn register(
        &mut self,
        id: impl Into<String>,
        provider: Arc<dyn Provider>,
    ) -> Result<(), String> {
        let id = id.into();
        if id.trim().is_empty() {
            return Err("Provider instance id must not be empty".into());
        }
        if self.instances.contains_key(&id) {
            return Err("Provider instance id is already registered".into());
        }
        self.instances.insert(id, provider);
        Ok(())
    }

    pub fn primary_id(&self) -> &str {
        &self.primary
    }

    pub fn descriptor(&self, id: &str) -> Option<ProviderDescriptor> {
        self.adapter(id).map(|provider| provider.descriptor())
    }

    pub(crate) fn adapter(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.built_in(id).or_else(|| self.named.get(id)).cloned()
    }

    /// A built-in instance the user has not removed.
    fn built_in(&self, id: &str) -> Option<&Arc<dyn Provider>> {
        self.instances
            .get(id)
            .filter(|_| !self.removed.contains(id))
    }

    /// A built-in instance's adapter, also while the user has it removed.
    pub(crate) fn registered(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.instances
            .get(id)
            .or_else(|| self.named.get(id))
            .cloned()
    }

    pub(crate) fn is_built_in(&self, id: &str) -> bool {
        self.instances.contains_key(id)
    }

    pub(crate) fn is_removed(&self, id: &str) -> bool {
        self.removed.contains(id)
    }

    /// Ids this build does not register are dropped: there is nothing to restore.
    pub(crate) fn set_removed(&mut self, ids: impl IntoIterator<Item = String>) {
        self.removed = ids
            .into_iter()
            .filter(|id| self.instances.contains_key(id))
            .collect();
    }

    /// The removed built-in providers, as they would be with `id` added or taken out.
    pub(crate) fn removed_with(&self, id: &str, removed: bool) -> Vec<RemovedProvider> {
        let mut ids = self.removed.clone();
        if removed {
            ids.insert(id.into());
        } else {
            ids.remove(id);
        }
        self.describe_removed(&ids)
    }

    pub(crate) fn removed_providers(&self) -> Vec<RemovedProvider> {
        self.describe_removed(&self.removed)
    }

    fn describe_removed(&self, ids: &BTreeSet<String>) -> Vec<RemovedProvider> {
        ids.iter()
            .filter_map(|id| {
                Some(RemovedProvider {
                    provider_instance: id.clone(),
                    provider: self.instances.get(id)?.descriptor().name,
                })
            })
            .collect()
    }

    /// The first available instance in draft preference order.
    pub(crate) fn starting_id(&self) -> Option<String> {
        self.instance_ids().into_iter().next()
    }

    pub(crate) fn supports_named_profiles(&self) -> bool {
        self.factory.is_some()
    }

    pub(crate) fn replace_profiles(
        &mut self,
        active: Vec<ProviderProfile>,
        retired: Vec<ProviderProfile>,
    ) {
        if let Some(factory) = &self.factory {
            self.named = active
                .iter()
                .map(|profile| {
                    let unchanged = self.active_profiles.iter().any(|prior| prior == profile);
                    let adapter = self
                        .named
                        .get(&profile.provider_instance)
                        .filter(|_| unchanged)
                        .cloned()
                        .unwrap_or_else(|| factory(profile));
                    (profile.provider_instance.clone(), adapter)
                })
                .collect();
        }
        self.history_revisions = super::provider_profiles::history_revisions(
            &self.active_profiles,
            &self.history_revisions,
            &active,
        );
        self.active_profiles = active;
        self.retired_profiles = retired;
    }

    pub(crate) fn binding_revision(&self, id: &str) -> Option<&str> {
        self.active_profiles
            .iter()
            .find(|profile| profile.provider_instance == id)
            .map(|profile| profile.revision.as_str())
    }

    /// Whether the instance no longer takes work: a profile that was removed or
    /// rebound, or a built-in provider the user removed.
    pub(crate) fn is_retired(&self, id: &str) -> bool {
        self.removed.contains(id)
            || self
                .retired_profiles
                .iter()
                .any(|profile| profile.provider_instance == id)
    }

    /// The configuration directory a named profile's folder check reads; none
    /// for a built-in instance or an unknown one.
    pub(crate) fn profile_home(&self, id: &str) -> Option<PathBuf> {
        if self.instances.contains_key(id) {
            return None;
        }
        self.active_profiles
            .iter()
            .find(|profile| profile.provider_instance == id)
            .map(|profile| PathBuf::from(&profile.config_home))
    }

    /// The instance's adapter when its profile folder is unchanged. This reads
    /// the disk: never call it under the engine state lock (GEN-157).
    pub(crate) fn get(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.checked(id, super::directory_identity::directory_unchanged)
    }

    /// As `get`, with the profile folder answered by a read already made
    /// outside the engine state lock.
    pub(crate) fn checked(
        &self,
        id: &str,
        home_unchanged: impl Fn(&Path) -> bool,
    ) -> Option<Arc<dyn Provider>> {
        if let Some(provider) = self.built_in(id) {
            return Some(provider.clone());
        }
        let profile = self
            .active_profiles
            .iter()
            .find(|profile| profile.provider_instance == id)?;
        if !home_unchanged(Path::new(&profile.config_home)) {
            return None;
        }
        self.named.get(id).cloned()
    }

    pub(super) fn for_saved_binding(
        &self,
        instance: &str,
        workspace: &Path,
        expected_home: &Option<PathBuf>,
    ) -> Option<Arc<dyn Provider>> {
        let provider = self.get(instance)?;
        (provider.configuration_directory(workspace) == *expected_home).then_some(provider)
    }

    pub(crate) fn reaper(&self, id: &str) -> Option<Arc<dyn Provider>> {
        if let Some(provider) = self.registered(id) {
            return Some(provider);
        }
        self.retired_profiles
            .iter()
            .find(|profile| profile.provider_instance == id)
            .and_then(|profile| self.factory.as_ref().map(|factory| factory(profile)))
    }

    pub(crate) fn check(&self, id: &str) -> Option<ProviderCheck> {
        let provider = self.adapter(id)?;
        let descriptor = provider.descriptor();
        Some(ProviderCheck {
            failure: None,
            sign_in: None,
            install: None,
            catalog_revision: None,
            work_mode_catalog: provider.work_mode_catalog(),
            provider_instance: id.into(),
            provider: descriptor.name,
            capabilities: descriptor.capabilities,
            check_required: descriptor.requires_setup,
            checking: false,
            availability: None,
            last_successful_catalog: None,
            error: None,
        })
    }

    pub(crate) fn checks(&self) -> impl Iterator<Item = (String, ProviderCheck)> + '_ {
        self.instance_ids()
            .into_iter()
            .filter_map(|id| self.check(&id).map(|check| (id, check)))
    }

    /// Draft preference order, with named profiles after all built-ins.
    pub(crate) fn instance_ids(&self) -> Vec<String> {
        let mut ids: Vec<_> = self
            .instances
            .keys()
            .filter(|id| !self.removed.contains(*id))
            .cloned()
            .collect();
        ids.sort_by_key(|id| match id.as_str() {
            id if id == self.primary.as_str() => 0,
            "default" | "codex" => 1,
            "claude" => 2,
            "antigravity" => 3,
            "opencode" => 4,
            _ => 5,
        });
        ids.extend(self.named.keys().cloned());
        ids
    }
}

/// A named profile's folder check, captured under the engine state lock and
/// made later on a blocking thread, so a stalled mount holds only that work.
pub(crate) struct ProfileFolder(Option<PathBuf>);

impl ProviderRegistry {
    pub(crate) fn profile_folder(&self, id: &str) -> ProfileFolder {
        ProfileFolder(self.profile_home(id))
    }
}

impl ProfileFolder {
    pub(crate) async fn unchanged(self) -> bool {
        let Some(home) = self.0 else {
            return true;
        };
        tokio::task::spawn_blocking(move || super::directory_identity::directory_unchanged(&home))
            .await
            .unwrap_or(false)
    }
}
