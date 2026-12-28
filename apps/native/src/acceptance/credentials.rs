//! Each keyring lookup builds a new handle. Keep the mock behind the handle
//! shared by identity so the host can read and retire its own keys.
use keyring::{
    Result,
    credential::{Credential, CredentialApi, CredentialBuilderApi},
    mock::MockCredential,
};
use std::{
    any::Any,
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(super) struct ProcessKeys(Mutex<HashMap<(String, String), Arc<MockCredential>>>);

impl CredentialBuilderApi for ProcessKeys {
    fn build(&self, target: Option<&str>, service: &str, user: &str) -> Result<Box<Credential>> {
        if target.is_some() {
            return Err(keyring::Error::NoEntry);
        }
        let mut keys = self.0.lock().map_err(|_| keyring::Error::NoEntry)?;
        Ok(Box::new(Handle(
            keys.entry((service.into(), user.into()))
                .or_default()
                .clone(),
        )))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct Handle(Arc<MockCredential>);

impl CredentialApi for Handle {
    fn set_secret(&self, secret: &[u8]) -> Result<()> {
        self.0.set_secret(secret)
    }
    fn get_secret(&self) -> Result<Vec<u8>> {
        self.0.get_secret()
    }
    fn delete_credential(&self) -> Result<()> {
        self.0.delete_credential()
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
