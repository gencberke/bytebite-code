//! Native acceptance never performs environment discovery, resolves an
//! installed profile, or inherits the user's Codex configuration.
use super::store;
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::path_spelling::canonical;
use bytebite_code_engine::ProviderRegistry;
use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

impl super::Host {
    #[cfg(test)]
    pub(crate) fn isolated(root: &tempfile::TempDir) -> Result<Arc<Self>, String> {
        let host = root.path().join("host");
        let peer = root.path().join(format!(
            "bytebite-code-scripted-codex{}",
            env::consts::EXE_SUFFIX
        ));
        for path in [&host, &peer] {
            if !path.exists() {
                std::fs::File::create_new(path).map_err(|e| e.to_string())?;
            }
        }
        let launch = Launch::configured(&host, |key| match key {
            "BYTEBITE_CODE_DATA_DIR" => Some(root.path().join("store")),
            "BYTEBITE_CODE_CODEX_EXECUTABLE" => Some(peer.clone()),
            _ => None,
        })?;
        let (host, _) = Self::open(None, launch)?.ok_or("The test profile was already active.")?;
        host.engine.read_settings()?;
        Ok(Arc::new(host))
    }

    /// Stage a complete, private acceptance store under a caller-owned
    /// temporary root. Dropping the root rolls back the rehearsal.
    pub fn rehearse_beta_profile(
        root: &tempfile::TempDir,
        json: &str,
        grants: &[&str],
    ) -> Result<PathBuf, String> {
        use crate::drafts::DraftStore;
        use std::fs;
        let candidate = root.path().join("candidate");
        let destination = candidate.join("store");
        match fs::symlink_metadata(&candidate) {
            Ok(meta)
                if meta.is_dir()
                    && destination
                        .join(".bytebite-native-acceptance.lock")
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file()) =>
            {
                // Recheck ownership and grants before acknowledging an
                // interrupted import. Never seed preferences a second time.
                let (directory, _owner) = store::acquire(&destination)?;
                DraftStore::verify_beta_candidate(&directory, json, grants)?;
                return Ok(destination);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err("Cannot publish over an existing candidate.".into()),
        }
        let stage = tempfile::tempdir_in(root.path()).map_err(|e| e.to_string())?;
        {
            let (directory, _owner) = store::acquire(&stage.path().join("store"))?;
            let drafts = DraftStore::open(&directory)?;
            drafts.import_beta_profile(json, grants)?;
            drafts.seed_local_preferences(&directory)?;
        }
        fs::rename(stage.path(), &candidate).map_err(|e| e.to_string())?;
        let _ = stage.keep();
        Ok(destination)
    }
}

pub(super) struct Launch {
    pub(super) store: PathBuf,
    peer: PathBuf,
    workspace: PathBuf,
    trace: Option<PathBuf>,
    #[cfg(feature = "driver")]
    live: Option<Live>,
}

/// An installed provider and its own home, for a measurement with real Turns.
/// Only a launch that names all three parts and no scripted peer gets one.
#[cfg(feature = "driver")]
struct Live {
    claude: bool,
    executable: PathBuf,
    home: PathBuf,
}

#[cfg(feature = "driver")]
impl Live {
    fn read(value: &impl Fn(&str) -> Option<PathBuf>) -> Result<Option<Self>, String> {
        let parts = [
            value("BYTEBITE_CODE_LIVE_PROVIDER"),
            value("BYTEBITE_CODE_LIVE_EXECUTABLE"),
            value("BYTEBITE_CODE_LIVE_HOME"),
        ];
        if parts.iter().all(Option::is_none) {
            return Ok(None);
        }
        let [Some(provider), Some(executable), Some(home)] = parts else {
            return Err("A live run needs a provider, its executable and its home.".into());
        };
        if value("BYTEBITE_CODE_CODEX_EXECUTABLE").is_some() {
            return Err("Choose the scripted peer or a live provider.".into());
        }
        if !executable.is_absolute()
            || !executable.is_file()
            || !home.is_absolute()
            || !home.is_dir()
        {
            return Err("Expected an installed executable and an existing home.".into());
        }
        Ok(Some(Self {
            claude: match provider.to_str() {
                Some("claude") => true,
                Some("codex") => false,
                _ => return Err("Expected codex or claude.".into()),
            },
            executable,
            home: canonical(home).map_err(|error| error.to_string())?,
        }))
    }
}

impl Launch {
    pub(super) fn read() -> Result<Self, String> {
        let host = env::current_exe().map_err(|error| error.to_string())?;
        Self::configured(&host, |key| env::var_os(key).map(PathBuf::from))
    }

    fn configured(host: &Path, value: impl Fn(&str) -> Option<PathBuf>) -> Result<Self, String> {
        let store = value("BYTEBITE_CODE_DATA_DIR")
            .ok_or("Set BYTEBITE_CODE_DATA_DIR to an isolated acceptance store.")?;
        #[cfg(feature = "driver")]
        if let Some(live) = Live::read(&value)? {
            return Ok(Self {
                store,
                peer: PathBuf::new(),
                workspace: Self::workspace(&value)?,
                trace: None,
                live: Some(live),
            });
        }
        let requested = value("BYTEBITE_CODE_CODEX_EXECUTABLE")
            .ok_or("Set BYTEBITE_CODE_CODEX_EXECUTABLE to the scripted Codex peer.")?;
        // Only the peer staged beside this executable is trusted. A symlink
        // from that name to an installed CLI must not pass the check.
        let peer = canonical(host)
            .map_err(|error| error.to_string())?
            .with_file_name(format!(
                "bytebite-code-scripted-codex{}",
                env::consts::EXE_SUFFIX
            ));
        if !requested.is_absolute()
            || canonical(&requested).ok().as_ref() != Some(&peer)
            || !peer.is_file()
        {
            return Err(
                "Acceptance requires the scripted Codex peer beside the native host.".into(),
            );
        }
        Ok(Self {
            store,
            peer,
            workspace: Self::workspace(&value)?,
            trace: value("BYTEBITE_CODE_CODEX_TRACE_DIR"),
            #[cfg(feature = "driver")]
            live: None,
        })
    }

    fn workspace(value: &impl Fn(&str) -> Option<PathBuf>) -> Result<PathBuf, String> {
        match value("BYTEBITE_CODE_WORKSPACE") {
            Some(path) if path.is_absolute() && path.is_dir() => {
                canonical(path).map_err(|error| error.to_string())
            }
            Some(_) => Err("Expected an absolute acceptance workspace directory.".into()),
            None => Ok(PathBuf::new()),
        }
    }

    pub(super) fn providers(self, directory: &Path) -> Result<(ProviderRegistry, PathBuf), String> {
        #[cfg(feature = "driver")]
        if let Some(live) = self.live {
            let provider: Arc<dyn bytebite_code_provider::Provider> = if live.claude {
                let claude = bytebite_code_claude::ClaudeProvider::new(live.executable);
                Arc::new(claude.with_home(live.home))
            } else {
                Arc::new(CodexProvider::new(live.executable).with_home(live.home))
            };
            return Ok((ProviderRegistry::new("default", provider)?, self.workspace));
        }
        // Let the host acquire its private store first, including its Windows ACL.
        #[cfg(feature = "driver")]
        if directory
            .with_file_name("control")
            .join("offline-grant")
            .is_file()
        {
            // A disabled saved host with public IDs only. No credential or
            // directory service is needed to revoke a local grant.
            use std::io::Write as _;
            std::fs::File::create_new(directory.join("remote-host.json"))
                .and_then(|mut file| file.write_all(include_bytes!("disabled-host.json")))
                .map_err(|error| error.to_string())?;
        }
        #[cfg(feature = "driver")]
        if directory
            .with_file_name("control")
            .join("idle-filter")
            .is_file()
        {
            use std::io::Write as _;
            std::fs::File::create_new(directory.join("activity-filters.json"))
                .and_then(|mut file| file.write_all(br#"{"filters":{"status":["idle"]}}"#))
                .map_err(|error| error.to_string())?;
        }
        // Only the multi-select driver uses Claude. Keep the existing host/peer
        // check and bind the second binary to this same private staging directory.
        #[cfg(feature = "driver")]
        if env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref() == Ok("question") {
            let peer = self.peer.with_file_name(format!(
                "bytebite-code-scripted-claude{}",
                env::consts::EXE_SUFFIX
            ));
            let control = directory.with_file_name("control");
            if !peer.is_file()
                || canonical(&peer).ok().as_ref() != Some(&peer)
                || peer.parent() != Some(directory.with_file_name("bin").as_path())
                || !control.is_dir()
                || canonical(&control).ok().as_ref() != Some(&control)
                || env::var_os("BYTEBITE_CODE_CLAUDE_CONTROL_DIR")
                    .map(PathBuf::from)
                    .as_ref()
                    != Some(&control)
            {
                return Err(
                    "Expected the private scripted Claude peer and control directory.".into(),
                );
            }
            let home = directory.join("claude-home");
            store::private_directory(&home)?;
            let claude = bytebite_code_claude::ClaudeProvider::new(peer).with_home(home);
            return Ok((
                ProviderRegistry::new("default", Arc::new(claude))?,
                self.workspace,
            ));
        }
        let home = directory.join("codex-home");
        store::private_directory(&home)?;
        let mut codex = CodexProvider::new(self.peer).with_home(home);
        if let Some(path) = self.trace {
            let trace = canonical(path).map_err(|error| error.to_string())?;
            if trace != directory.with_file_name("trace") || !trace.is_dir() {
                return Err(
                    "Expected a dedicated trace directory beside the acceptance store.".into(),
                );
            }
            codex.trace_dir = Some(trace);
        }
        // No named factory: saved profiles cannot substitute another binary.
        #[cfg(feature = "driver")]
        if directory
            .with_file_name("control")
            .join("primary-signed-out")
            .is_file()
        {
            // Two independent homes, one verified scripted binary. Keep the
            // shared trace lock so their passive checks cannot interleave lines.
            let second_home = directory.join("second-home");
            store::private_directory(&second_home)?;
            let second = codex.clone().with_home(second_home);
            let mut providers = ProviderRegistry::new("default", Arc::new(codex))?;
            providers.register("second", Arc::new(second))?;
            return Ok((providers, self.workspace));
        }
        Ok((
            ProviderRegistry::new("default", Arc::new(codex))?,
            self.workspace,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rehearsal_uses_the_real_acceptance_lock_and_refuses_concurrent_activation() {
        let root = tempfile::tempdir().unwrap();
        let input = r#"{"version":1,"transferId":"acceptance","localStorage":{}}"#;
        let publish = || super::super::Host::rehearse_beta_profile(&root, input, &[]);
        let path = publish().unwrap();
        let (_, active) = store::acquire(&path).unwrap();
        assert!(publish().is_err());
        drop(active);
        assert_eq!(publish().unwrap(), path);
    }

    #[cfg(feature = "driver")]
    #[test]
    fn a_live_provider_needs_every_part_and_no_scripted_peer() {
        let root = tempfile::tempdir().unwrap();
        let installed = root.path().join("claude");
        fs::write(&installed, []).unwrap();
        let configure = |given: &[(&str, &Path)]| {
            Launch::configured(&installed, |key| {
                (key == "BYTEBITE_CODE_DATA_DIR")
                    .then(|| root.path().join("store"))
                    .or_else(|| {
                        let found = given.iter().find(|(name, _)| *name == key)?;
                        Some(found.1.to_owned())
                    })
            })
        };
        let all = [
            ("BYTEBITE_CODE_LIVE_PROVIDER", Path::new("claude")),
            ("BYTEBITE_CODE_LIVE_EXECUTABLE", &installed),
            ("BYTEBITE_CODE_LIVE_HOME", root.path()),
            ("BYTEBITE_CODE_CODEX_EXECUTABLE", &installed),
        ];
        assert!(configure(&all[..3]).unwrap().live.unwrap().claude);
        assert!(configure(&all).is_err());
        for missing in 0..3 {
            let mut part = all[..3].to_vec();
            part.remove(missing);
            assert!(configure(&part).is_err());
        }
    }

    #[test]
    fn missing_configuration_or_an_installed_executable_never_selects_a_provider() {
        let root = env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        let host = root.join("host");
        let installed = root.join("codex");
        let peer = root.join(format!(
            "bytebite-code-scripted-codex{}",
            env::consts::EXE_SUFFIX
        ));
        fs::write(&host, []).unwrap();
        fs::write(&installed, []).unwrap();
        let configure = |store: Option<PathBuf>, executable: Option<PathBuf>| {
            Launch::configured(&host, |key| match key {
                "BYTEBITE_CODE_DATA_DIR" => store.clone(),
                "BYTEBITE_CODE_CODEX_EXECUTABLE" => executable.clone(),
                _ => None,
            })
        };
        let store = root.join("store");
        assert!(configure(Some(store.clone()), None).is_err());
        assert!(configure(Some(store.clone()), Some(installed.clone())).is_err());
        assert!(configure(Some(store.clone()), Some(peer.clone())).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&installed, &peer).unwrap();
            assert!(configure(Some(store.clone()), Some(peer.clone())).is_err());
            fs::remove_file(&peer).unwrap();
        }
        fs::write(&peer, []).unwrap();
        assert!(configure(None, Some(peer.clone())).is_err());
        let launch = configure(Some(store.clone()), Some(peer.clone())).unwrap();
        assert_eq!(launch.peer, canonical(peer).unwrap());
        assert!(!store.exists());
        let (directory, owner) = store::acquire(&store).unwrap();
        let (registry, _) = launch.providers(&directory).unwrap();
        assert_eq!(registry.descriptor("default").unwrap().name, "Codex");
        for installed in ["claude", "antigravity", "opencode"] {
            assert!(registry.descriptor(installed).is_none());
        }
        drop(owner);
        fs::remove_dir_all(root).unwrap();
    }
}
