//! One private marker per attempt. A crash cannot make the same document
//! auto-run at the next launch. Clean cancellation removes just its own marker.
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const PREFIX: &str = ".page-start-";

#[derive(Clone)]
pub struct Target(String);

#[derive(Clone)]
pub struct Marker {
    target: Target,
    path: PathBuf,
}

pub fn target(session: &str, workspace: &str, path: &str) -> Target {
    let mut hash = Sha256::new();
    for field in [session, workspace, path] {
        hash.update((field.len() as u64).to_le_bytes());
        hash.update(field.as_bytes());
    }
    Target(format!("{:x}", hash.finalize()))
}

pub struct Recovery {
    directory: PathBuf,
    prior: Option<HashMap<String, Vec<PathBuf>>>,
}

impl Recovery {
    // The store is already private and exclusively owned by this process.
    pub(crate) fn open(directory: &Path) -> Self {
        Self {
            directory: directory.to_owned(),
            prior: scan(directory).ok(),
        }
    }

    pub fn held(&self, target: &Target) -> bool {
        self.prior
            .as_ref()
            .is_some_and(|prior| prior.contains_key(&target.0))
    }

    pub fn prepare(&self, target: &Target) -> Result<Marker, String> {
        if self.prior.is_none() {
            return Err("Could not check page recovery.".into());
        }
        Ok(Marker {
            target: target.clone(),
            path: self
                .directory
                .join(format!("{PREFIX}{}-{}", target.0, Uuid::new_v4())),
        })
    }

    pub fn responsive(&mut self, mut pending: Pending) {
        if let Some(paths) = self
            .prior
            .as_mut()
            .and_then(|prior| prior.remove(&pending.target.0))
        {
            pending.paths.extend(paths);
        }
    }
}

fn scan(directory: &Path) -> io::Result<HashMap<String, Vec<PathBuf>>> {
    let mut prior: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some((target, token)) = name
            .to_str()
            .and_then(|n| n.strip_prefix(PREFIX))
            .and_then(|n| n.split_once('-'))
        else {
            continue;
        };
        if target.len() == 64
            && target.bytes().all(|b| b.is_ascii_hexdigit())
            && Uuid::try_parse(token).is_ok()
            && entry.file_type()?.is_file()
        {
            prior
                .entry(target.to_owned())
                .or_default()
                .push(entry.path());
        }
    }
    Ok(prior)
}

pub struct Pending {
    target: Target,
    paths: Vec<PathBuf>,
}
impl Pending {
    pub fn record(Marker { target, path }: Marker) -> Result<Self, String> {
        let file =
            fs::File::create_new(&path).map_err(|_| "Could not protect this page on restart.")?;
        let pending = Self {
            target,
            paths: vec![path],
        };
        file.sync_all()
            .map_err(|_| "Could not protect this page on restart.")?;
        Ok(pending)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let paths = std::mem::take(&mut self.paths);
        let clear = move || {
            for path in paths {
                let _ = fs::remove_file(path);
            }
        };
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn_blocking(clear);
        } else {
            clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_start_waits_for_this_document_to_respond_even_after_a_cancelled_retry() {
        let dir = tempfile::tempdir().unwrap();
        let store = Recovery::open(dir.path());
        let key = target("s", "root", "card.html");
        let path = store.prepare(&key).unwrap().path;
        assert!(!path.to_string_lossy().contains("card.html"));
        fs::File::create_new(path).unwrap(); // same disk state as abrupt termination
        let mut restart = Recovery::open(dir.path());
        assert!(restart.held(&key));
        assert!(!restart.held(&target("other", "root", "card.html")));
        assert!(!restart.held(&target("s", "other", "card.html")));
        drop(Pending::record(restart.prepare(&key).unwrap()).unwrap());
        assert!(Recovery::open(dir.path()).held(&key));
        let run = Pending::record(restart.prepare(&key).unwrap()).unwrap();
        restart.responsive(run);
        assert!(!restart.held(&key));
        assert!(!Recovery::open(dir.path()).held(&key));
    }
    #[test]
    fn settling_one_card_does_not_erase_a_concurrent_start() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Recovery::open(dir.path());
        let key = target("s", "r", "p");
        let first = Pending::record(store.prepare(&key).unwrap()).unwrap();
        let second = Pending::record(store.prepare(&key).unwrap()).unwrap();
        store.responsive(first);
        assert!(Recovery::open(dir.path()).held(&key));
        drop(second);
        assert!(!Recovery::open(dir.path()).held(&key));
        assert!(
            Recovery::open(&dir.path().join("missing"))
                .prepare(&key)
                .is_err()
        );
    }
}
