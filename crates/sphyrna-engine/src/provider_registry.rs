use sphyrna_provider::{Provider, ProviderDescriptor};
use std::{collections::BTreeMap, sync::Arc};

/// Immutable once passed to an Engine. A Session keeps the instance id it used.
#[derive(Clone)]
pub struct ProviderRegistry {
    primary: String,
    instances: BTreeMap<String, Arc<dyn Provider>>,
}

impl ProviderRegistry {
    pub fn new(primary: impl Into<String>, provider: Arc<dyn Provider>) -> Result<Self, String> {
        let primary = primary.into();
        if primary.trim().is_empty() {
            return Err("Provider instance id must not be empty".into());
        }
        let mut instances = BTreeMap::new();
        instances.insert(primary.clone(), provider);
        Ok(Self { primary, instances })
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
        self.instances.get(id).map(|provider| provider.descriptor())
    }

    pub(crate) fn get(&self, id: &str) -> Option<Arc<dyn Provider>> {
        self.instances.get(id).cloned()
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, Arc<dyn Provider>)> + '_ {
        self.instances
            .iter()
            .map(|(id, provider)| (id.as_str(), provider.clone()))
    }

    pub(crate) fn primary(&self) -> Arc<dyn Provider> {
        self.get(&self.primary)
            .expect("primary instance is registered")
    }
}
