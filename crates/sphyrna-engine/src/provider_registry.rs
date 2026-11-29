use sphyrna_contracts::{ProviderCheck, ProviderProfile};
use sphyrna_provider::{Provider, ProviderDescriptor};
use std::{
    collections::BTreeMap,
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
    named: BTreeMap<String, Arc<dyn Provider>>,
    factory: Option<NamedFactory>,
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
            named: BTreeMap::new(),
            factory: None,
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
        self.instances
            .get(id)
            .or_else(|| self.named.get(id))
            .cloned()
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
        self.active_profiles = active;
        self.retired_profiles = retired;
    }

    pub(crate) fn binding_revision(&self, id: &str) -> Option<&str> {
        self.active_profiles
            .iter()
            .find(|profile| profile.provider_instance == id)
            .map(|profile| profile.revision.as_str())
    }

    pub(crate) fn is_retired(&self, id: &str) -> bool {
        self.retired_profiles
            .iter()
            .any(|profile| profile.provider_instance == id)
    }

    pub(crate) fn get(&self, id: &str) -> Option<Arc<dyn Provider>> {
        if let Some(provider) = self.instances.get(id) {
            return Some(provider.clone());
        }
        let profile = self
            .active_profiles
            .iter()
            .find(|profile| profile.provider_instance == id)?;
        let home = Path::new(&profile.config_home);
        if !super::directory_identity::directory_unchanged(home) {
            return None;
        }
        self.named.get(id).cloned()
    }

    pub(crate) fn for_saved_session(
        &self,
        session: &sphyrna_contracts::SessionSummary,
    ) -> Option<Arc<dyn Provider>> {
        self.for_saved_binding(
            &session.provider_instance,
            Path::new(&session.workspace),
            &session.provider_config_home,
        )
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
        if let Some(provider) = self.instances.get(id).or_else(|| self.named.get(id)) {
            return Some(provider.clone());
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
            sign_in: None,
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
        self.instances
            .keys()
            .chain(self.named.keys())
            .filter_map(|id| self.check(id).map(|check| (id.clone(), check)))
    }

    /// Built-in and named instance ids, built-in first.
    pub(crate) fn instance_ids(&self) -> Vec<String> {
        self.instances
            .keys()
            .chain(self.named.keys())
            .cloned()
            .collect()
    }

    pub(crate) fn primary(&self) -> Arc<dyn Provider> {
        self.instances[&self.primary].clone()
    }
}
