//! A second launch can only ask for the existing window. The store lock is
//! still authoritative. No command line, working directory or URL crosses.
use async_channel::Receiver;
use sha2::{Digest, Sha256};
use std::path::Path;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

fn name(directory: &Path) -> String {
    let digest = Sha256::digest(directory.as_os_str().as_encoded_bytes());
    format!("dev.bytebite.code.native.p{digest:x}")
}

pub(super) fn listen(directory: &Path) -> Option<Receiver<()>> {
    let (send, receive) = async_channel::bounded(1);
    platform::listen(name(directory), send).then_some(receive)
}

pub(super) fn request(directory: &Path) -> bool {
    platform::request(&name(directory))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::host::store;
    use std::time::Duration;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn locked_profile_accepts_only_a_reopen_for_its_own_window() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(store::NAME);
        let (directory, owner) = store::acquire(&path).unwrap();
        let wake = listen(&directory).unwrap();
        let other = root.path().join("another");
        assert!(
            !tokio::task::spawn_blocking(move || request(&other))
                .await
                .unwrap()
        );
        assert!(wake.is_empty());
        for _ in 0..2 {
            let (contender, busy) = store::claim(&path).unwrap();
            assert!(busy.is_none());
            assert!(
                tokio::task::spawn_blocking(move || request(&contender))
                    .await
                    .unwrap()
            );
            tokio::time::timeout(Duration::from_secs(2), wake.recv())
                .await
                .unwrap()
                .unwrap();
        }
        assert!(store::acquire(&path).is_err());
        wake.close();
        drop(owner);
        assert!(store::acquire(&path).is_ok());
    }
}
