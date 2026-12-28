//! All remote paths stay wire strings. The host owns filesystem confinement
//! and rechecks directory identity and entry revision at publication.
use super::{Peer, Remote, Scope};
use crate::remote::owned_read;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{RemoteFileEntry, RemoteIoCall as Call, RemoteIoReply as Reply};
use sha2::{Digest, Sha256};

pub(super) const LIMIT: u64 = 32 * 1024 * 1024;
const BLOCK: usize = 48 * 1024;
const MAX_BLOCK: usize = 4 * BLOCK;
const INVALID: &str = "The remote computer returned inconsistent file information.";
const UNAVAILABLE: &str = "Remote file access changed. Reopen Files to check the session.";
pub(super) type Result<T> = std::result::Result<T, String>;

pub(super) fn validate(path: &str) -> Result<()> {
    if path.len() > 2048 || path.split('/').count() > 64 || !path.split('/').all(name) {
        return Err("Enter a workspace-relative file path using / between folders.".into());
    }
    Ok(())
}

fn name(value: &str) -> bool {
    if value.is_empty()
        || value.len() > 255
        || value.ends_with([' ', '.'])
        || value.eq_ignore_ascii_case(".git")
        || value
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return false;
    }
    let stem = value
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    })
}

pub(super) fn join(folder: &str, file: &str) -> String {
    if folder.is_empty() {
        file.into()
    } else {
        format!("{folder}/{file}")
    }
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

pub(super) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(super) struct Page {
    pub items: Vec<RemoteFileEntry>,
    pub next: Option<String>,
}

fn page(reply: Reply, after: Option<&str>) -> Result<Page> {
    let Reply::Directory { items, next } = reply else {
        return Err(INVALID.into());
    };
    if items.len() > 128 {
        return Err(INVALID.into());
    }
    let mut previous = after;
    for entry in &items {
        if !name(&entry.name)
            || entry.size > LIMIT
            || (entry.directory && entry.size != 0)
            || previous.is_some_and(|p| entry.name.as_str() <= p)
        {
            return Err(INVALID.into());
        }
        previous = Some(&entry.name);
    }
    // The host may filter inaccessible entries after computing its page cursor.
    if next.as_deref().is_some_and(|n| {
        !name(n) || after.is_some_and(|a| n <= a) || previous.is_some_and(|p| n < p)
    }) {
        return Err(INVALID.into());
    }
    Ok(Page { items, next })
}

#[derive(Clone)]
pub(super) struct Route {
    pub remote: Remote,
    pub peer: Peer,
    pub session: String,
    pub epoch: String,
    pub workspace: String,
}

impl Route {
    pub async fn check(&self) -> Result<()> {
        // Return to the owning GPUI task between requests. A closed panel
        // must not continue to the session read after a slow lease refresh.
        let route = self.clone();
        owned_read(async move { route.remote.cursor(&route.peer).await })
            .await
            .map_err(|_| UNAVAILABLE)?
            .map_err(|_| UNAVAILABLE)?;
        let route = self.clone();
        owned_read(async move {
            let view = route
                .remote
                .control(&route.peer, &route.session, &route.epoch)
                .await?;
            if view.control.summary.archive.is_some()
                || view.control.summary.workspace != route.workspace
            {
                return Err(UNAVAILABLE.to_string());
            }
            Ok(())
        })
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE.to_string())
    }

    async fn call(&self, call: Call) -> Result<Reply> {
        let route = self.clone();
        // A read belongs to its panel. Once a write has been handed to the
        // host, closing the panel cannot tell us whether the host applied it.
        let write = matches!(call, Call::UploadChunk { .. } | Call::UploadCommit { .. });
        let request = async move { route.remote.file(&route.peer, &route.session, call).await };
        if write {
            tokio::spawn(request).await
        } else {
            owned_read(request).await
        }
        .map_err(|_| UNAVAILABLE)?
    }

    pub async fn list(&self, path: String, after: Option<String>) -> Result<Page> {
        if !path.is_empty() {
            validate(&path)?;
        }
        if after.as_deref().is_some_and(|n| !name(n)) {
            return Err(INVALID.into());
        }
        self.check().await?;
        let reply = self
            .call(Call::FileList {
                session_id: self.session.clone(),
                path,
                after: after.clone(),
            })
            .await?;
        page(reply, after.as_deref())
    }

    pub async fn inspect(&self, path: &str) -> Result<Option<(String, u64)>> {
        validate(path)?;
        self.check().await?;
        match self
            .call(Call::FileInspect {
                session_id: self.session.clone(),
                path: path.into(),
            })
            .await?
        {
            Reply::File {
                version: None,
                size: 0,
            } => Ok(None),
            Reply::File {
                version: Some(v),
                size,
            } if valid_digest(&v) && size <= LIMIT => Ok(Some((v, size))),
            _ => Err(INVALID.into()),
        }
    }

    pub async fn begin(
        self,
        path: String,
        upload: Option<Upload>,
        preview: bool,
    ) -> Result<Transfer> {
        validate(&path)?;
        let writing = upload.is_some();
        if writing && preview
            || !self.peer.permits(if writing {
                Scope::FileWrite
            } else {
                Scope::FileRead
            })
        {
            return Err(UNAVAILABLE.into());
        }
        self.check().await?;
        let session_id = self.session.clone();
        let call = match &upload {
            Some(file) => Call::UploadStart {
                session_id,
                path: path.clone(),
                size: file.bytes.len() as u64,
                sha256: file.digest.clone(),
                expected_version: file.version.clone(),
            },
            None => Call::DownloadStart {
                session_id,
                path: path.clone(),
            },
        };
        // Create the lease inside the task. Even if a picker or panel goes
        // away during Start, a late reply drops the lease and sends Cancel.
        tokio::spawn(async move {
            let reply = self.remote.file(&self.peer, &self.session, call).await?;
            let Reply::Transfer {
                path: actual,
                transfer_id: id,
                size,
                offset,
                sha256,
            } = reply
            else {
                return Err(INVALID.into());
            };
            if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
                return Err(INVALID.into());
            }
            let lease = Lease {
                route: self,
                id,
                writing,
                committed: false,
            };
            if size > LIMIT
                || offset != 0
                || actual != path
                || !valid_digest(&sha256)
                || upload
                    .as_ref()
                    .is_some_and(|f| f.digest != sha256 || f.bytes.len() as u64 != size)
            {
                return Err(INVALID.into());
            }
            let limit = if preview {
                (size as usize).min(2 * BLOCK)
            } else {
                size as usize
            };
            let bytes = upload
                .map(|u| u.bytes)
                .unwrap_or_else(|| Vec::with_capacity(limit));
            Ok(Transfer {
                lease,
                path,
                size,
                sha256,
                bytes,
                limit,
                offset: 0,
                preview,
            })
        })
        .await
        .map_err(|_| UNAVAILABLE)?
    }
}

pub(super) struct Upload {
    pub bytes: Vec<u8>,
    pub digest: String,
    pub version: Option<String>,
}

struct Lease {
    route: Route,
    id: String,
    writing: bool,
    committed: bool,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        let route = self.route.clone();
        let call = Call::TransferCancel {
            session_id: route.session.clone(),
            transfer_id: self.id.clone(),
            upload: self.writing,
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = route.remote.file(&route.peer, &route.session, call).await;
            });
        }
    }
}

pub(super) struct Transfer {
    lease: Lease,
    pub path: String,
    pub size: u64,
    pub sha256: String,
    bytes: Vec<u8>,
    limit: usize,
    pub offset: usize,
    pub preview: bool,
}

fn block(reply: Reply, position: usize, remaining: usize, preview: bool) -> Result<Vec<u8>> {
    let Reply::Chunk {
        offset,
        next_offset,
        data,
    } = reply
    else {
        return Err(INVALID.into());
    };
    let maximum = remaining.min(if preview { BLOCK } else { MAX_BLOCK });
    if offset != position as u64 || data.len() > maximum.div_ceil(3) * 4 || data.is_empty() {
        return Err(INVALID.into());
    }
    let bytes = STANDARD.decode(data).map_err(|_| INVALID)?;
    if bytes.is_empty()
        || bytes.len() > maximum
        || (preview && bytes.len() != maximum)
        || next_offset != offset + bytes.len() as u64
    {
        return Err(INVALID.into());
    }
    Ok(bytes)
}

impl Transfer {
    #[cfg(all(test, feature = "driver"))]
    pub(super) fn paused(route: Route, writing: bool) -> Self {
        let bytes = b"partially transferred".to_vec();
        let offset = 4;
        Self {
            lease: Lease {
                route,
                id: "transfer".into(),
                writing,
                // The test owns no host lease to cancel.
                committed: true,
            },
            path: "file.txt".into(),
            size: bytes.len() as u64,
            sha256: digest(&bytes),
            limit: bytes.len(),
            bytes: if writing {
                bytes
            } else {
                bytes[..offset].to_vec()
            },
            offset,
            preview: false,
        }
    }

    pub(super) fn route(&self) -> &Route {
        &self.lease.route
    }

    pub fn upload(&self) -> bool {
        self.lease.writing
    }
    pub fn more(&self) -> bool {
        self.offset < self.limit
    }

    fn acknowledged(&self, reply: Reply, expected: usize) -> Result<()> {
        match reply {
            Reply::Transfer {
                path,
                transfer_id,
                offset,
                size,
                sha256,
            } if path == self.path
                && transfer_id == self.lease.id
                && offset == expected as u64
                && size == self.size
                && sha256 == self.sha256 =>
            {
                Ok(())
            }
            _ => Err("The transfer changed. Cancel it and start again.".into()),
        }
    }
    /// The panel owns the paused bytes and lease while this read is pending.
    pub fn resume_status(&self) -> impl Future<Output = Result<Reply>> + use<> {
        let route = self.lease.route.clone();
        let call = Call::TransferStatus {
            session_id: route.session.clone(),
            transfer_id: self.lease.id.clone(),
            upload: self.upload(),
        };
        async move {
            route.check().await?;
            route.call(call).await
        }
    }

    pub fn check_resume(&self, reply: Reply) -> Result<()> {
        self.acknowledged(reply, self.offset)
    }
    pub async fn step(&mut self) -> Result<()> {
        let route = &self.lease.route;
        let session_id = route.session.clone();
        let transfer_id = self.lease.id.clone();
        let offset = self.offset as u64;
        if self.upload() {
            let end = (self.offset + BLOCK).min(self.limit);
            let data = STANDARD.encode(&self.bytes[self.offset..end]);
            let reply = route
                .call(Call::UploadChunk {
                    session_id,
                    transfer_id,
                    offset,
                    data,
                })
                .await?;
            self.acknowledged(reply, end)?;
            self.offset = end;
        } else {
            let reply = route
                .call(Call::DownloadChunk {
                    session_id,
                    transfer_id,
                    offset,
                })
                .await?;
            let chunk = block(reply, self.offset, self.limit - self.offset, self.preview)?;
            self.bytes.extend(chunk);
            self.offset = self.bytes.len();
        }
        Ok(())
    }
    pub async fn commit(mut self, publishing: impl FnOnce() -> Result<()>) -> Result<()> {
        if !self.upload() || self.more() {
            return Err(INVALID.into());
        }
        let route = &self.lease.route;
        route.check().await?;
        publishing()?;
        if matches!(
            route
                .call(Call::UploadCommit {
                    session_id: route.session.clone(),
                    transfer_id: self.lease.id.clone()
                })
                .await,
            Ok(Reply::Ok {})
        ) {
            self.lease.committed = true;
            Ok(())
        } else {
            Err(super::UNCONFIRMED.into())
        }
    }
    pub async fn verified(self) -> Result<Vec<u8>> {
        if self.upload() || self.more() || self.bytes.len() != self.limit {
            return Err(INVALID.into());
        }
        let complete = self.bytes.len() as u64 == self.size;
        let bytes = self.bytes;
        let expected = self.sha256;
        drop(self.lease);
        tokio::task::spawn_blocking(move || {
            if complete && digest(&bytes) != expected {
                return Err("File verification failed. No data was saved.".into());
            }
            Ok(bytes)
        })
        .await
        .map_err(|_| INVALID)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn paths_are_portable_workspace_names_only() {
        assert!(validate("notes/öne çıkış.md").is_ok());
        for path in [
            "../x",
            "/x",
            "x//a",
            ".Git/index",
            "D:/out",
            "a\\b",
            "a:fork",
            "AUX.log",
            "a/b.",
            "a/CON",
            "a\0b",
        ] {
            assert!(validate(path).is_err(), "{path:?}");
        }
        assert!(validate(&["a"; 65].join("/")).is_err());
        assert!(validate(&"a".repeat(256)).is_err());
    }

    #[::core::prelude::v1::test]
    fn folder_pages_cannot_redirect_the_path_or_replay_the_cursor() {
        let listing = |names: &[&str], next: &str| Reply::Directory {
            items: names
                .iter()
                .map(|s| RemoteFileEntry {
                    name: (*s).into(),
                    directory: false,
                    size: 1,
                })
                .collect(),
            next: Some(next.into()),
        };
        assert!(page(listing(&["b", "c"], "d"), Some("a")).is_ok());
        assert!(page(listing(&["b", "b"], "b"), None).is_err());
        assert!(page(listing(&["b/c"], "z"), None).is_err());
        assert!(page(listing(&[], "a"), Some("a")).is_err());
        assert!(page(listing(&["z"], "c"), Some("b")).is_err());
    }

    #[::core::prelude::v1::test]
    fn blocks_must_advance_from_exact_offset_and_fit_verified_snapshot() {
        let reply = |offset, next_offset, bytes: &[u8]| Reply::Chunk {
            offset,
            next_offset,
            data: STANDARD.encode(bytes),
        };
        assert_eq!(block(reply(2, 5, b"abc"), 2, 3, true).unwrap(), b"abc");
        assert!(block(reply(3, 6, b"abc"), 2, 3, true).is_err());
        assert!(block(reply(2, 6, b"abc"), 2, 3, false).is_err());
        assert!(block(reply(2, 5, b"abc"), 2, 2, false).is_err());
        assert!(block(reply(2, 4, b"ab"), 2, 3, true).is_err());
        assert!(block(reply(2, 2, b""), 2, 3, false).is_err());
        assert!(
            block(
                reply(0, MAX_BLOCK as u64 + 1, &vec![0; MAX_BLOCK + 1]),
                0,
                MAX_BLOCK + 1,
                false
            )
            .is_err()
        );
    }
}
