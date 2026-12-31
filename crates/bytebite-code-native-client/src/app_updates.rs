//! Release selection, verification and the desktop restart decision.
//! Only a distribution host can supply a transport, key and installer.
mod session;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
pub use session::{AppUpdates, CHANNEL, Completed, Job, Phase, Restart, Step};
use std::{
    fs::File,
    io::{self, Read, Seek, Write},
    sync::atomic::{AtomicBool, Ordering},
};

const CATALOG_LIMIT: u64 = 8 * 1024 * 1024;
const SIGNATURE_LIMIT: u64 = 64 * 1024;
const PACKAGE_LIMIT: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Beta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    WindowsX64,
    MacArm64,
    MacX64,
    DebianX64,
    ArchX64,
}

impl Package {
    pub fn name(self) -> &'static str {
        match self {
            Self::WindowsX64 => "ByteBite-Code-windows-x64-setup.exe",
            Self::MacArm64 => "ByteBite-Code-macos-arm64.app.tar.gz",
            Self::MacX64 => "ByteBite-Code-macos-x64.app.tar.gz",
            Self::DebianX64 => "ByteBite-Code-linux-x64.deb",
            Self::ArchX64 => "ByteBite-Code-linux-x64.pkg.tar.zst",
        }
    }

    fn signature(self) -> String {
        // The adjacent Arch .sig belongs to pacman.
        let suffix = if self == Self::ArchX64 {
            ".updater.sig"
        } else {
            ".sig"
        };
        format!("{}{suffix}", self.name())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidCatalog,
    ReleaseChanged,
    TooLarge,
    Cancelled,
    Transfer,
    Storage,
    Signature,
    SignedVersion,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Version,
    /// Untrusted release text. Display without links or media.
    pub notes: String,
    channel: Channel,
    package: Package,
}

pub struct Updates {
    installed: Version,
    package: Package,
    key: PublicKey,
}

impl Updates {
    /// Package identity and verification key come from the distribution host,
    /// never the catalog or a user-selected release.
    pub fn new(installed: Version, package: Package, key: PublicKey) -> Self {
        Self {
            installed,
            package,
            key,
        }
    }

    pub fn check(&self, channel: Channel, catalog: impl Read) -> Result<Option<Offer>, Error> {
        let catalog = bounded_bytes(catalog, CATALOG_LIMIT)?;
        let releases: Vec<Release> =
            serde_json::from_slice(&catalog).map_err(|_| Error::InvalidCatalog)?;
        let package = self.package;
        let signature = package.signature();
        let offer = releases
            .into_iter()
            .take(100)
            .filter_map(|release| {
                if release.draft || (release.prerelease && channel == Channel::Stable) {
                    return None;
                }
                let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
                if version <= self.installed || !version.build.is_empty() {
                    return None;
                }
                if !version.pre.is_empty() {
                    let number = version.pre.as_str().strip_prefix("beta.")?;
                    if channel != Channel::Beta
                        || number.is_empty()
                        || number.starts_with('0')
                        || !number.bytes().all(|b| b.is_ascii_digit())
                    {
                        return None;
                    }
                }
                let has = |name: &str| release.assets.iter().any(|asset| asset.name == name);
                if !has(package.name()) || !has(&signature) {
                    return None;
                }
                Some(Offer {
                    version,
                    notes: update_notes(release.body.as_deref().unwrap_or_default()).to_owned(),
                    channel,
                    package,
                })
            })
            .max_by(|a, b| a.version.cmp(&b.version));
        Ok(offer)
    }

    /// Recheck the confirmed offer before requesting either asset. The
    /// transport receives only a parsed version and a fixed package name.
    /// Run on a worker. Cancellation is cooperative between blocking reads.
    pub fn download<R: Read>(
        &self,
        offer: &Offer,
        fresh_catalog: impl Read,
        mut fetch: impl FnMut(&Version, &str) -> io::Result<R>,
        cancelled: &AtomicBool,
    ) -> Result<VerifiedPackage, Error> {
        ensure_active(cancelled)?;
        let fresh = self.check(offer.channel, fresh_catalog)?;
        if fresh.as_ref() != Some(offer) {
            return Err(Error::ReleaseChanged);
        }
        ensure_active(cancelled)?;
        let signature =
            fetch(&offer.version, &self.package.signature()).map_err(|_| Error::Transfer)?;
        let encoded = bounded_bytes(signature, SIGNATURE_LIMIT)?;
        let encoded = std::str::from_utf8(&encoded).map_err(|_| Error::Signature)?;
        let decoded = STANDARD
            .decode(encoded.trim())
            .map_err(|_| Error::Signature)?;
        let signature =
            Signature::decode(std::str::from_utf8(&decoded).map_err(|_| Error::Signature)?)
                .map_err(|_| Error::Signature)?;
        let mut verifier = self
            .key
            .verify_stream(&signature)
            .map_err(|_| Error::Signature)?;
        ensure_active(cancelled)?;
        let mut body = fetch(&offer.version, self.package.name()).map_err(|_| Error::Transfer)?;
        let mut file = tempfile::tempfile().map_err(|_| Error::Storage)?;
        stream_package(&mut body, PACKAGE_LIMIT, cancelled, |chunk| {
            verifier.update(chunk);
            file.write_all(chunk).map_err(|_| Error::Storage)
        })?;
        verifier.finalize().map_err(|_| Error::Signature)?;
        if !signature
            .trusted_comment()
            .ends_with(&format!("\tversion:{}", offer.version))
        {
            return Err(Error::SignedVersion);
        }
        file.rewind().map_err(|_| Error::Storage)?;
        ensure_active(cancelled)?;
        Ok(VerifiedPackage {
            file,
            version: offer.version.clone(),
            package: self.package,
        })
    }
}

fn stream_package(
    mut body: impl Read,
    limit: u64,
    cancelled: &AtomicBool,
    mut consume: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut buffer = [0; 32 * 1024];
    let mut length = 0;
    loop {
        ensure_active(cancelled)?;
        let read = body.read(&mut buffer).map_err(|_| Error::Transfer)?;
        ensure_active(cancelled)?;
        if read == 0 {
            break;
        }
        length += read as u64;
        if length > limit {
            return Err(Error::TooLarge);
        }
        consume(&buffer[..read])?;
    }
    if length == 0 {
        return Err(Error::Transfer);
    }
    Ok(())
}

fn ensure_active(cancelled: &AtomicBool) -> Result<(), Error> {
    if cancelled.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

fn bounded_bytes(reader: impl Read, limit: u64) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|_| Error::Transfer)?;
    if data.len() as u64 > limit {
        return Err(Error::TooLarge);
    }
    Ok(data)
}

/// Dropping the handle discards the temporary contents on every outcome.
#[derive(Debug)]
pub struct VerifiedPackage {
    file: File,
    version: Version,
    package: Package,
}

impl VerifiedPackage {
    pub fn version(&self) -> &Version {
        &self.version
    }
    pub fn package(&self) -> Package {
        self.package
    }
}

impl Read for VerifiedPackage {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.file.read(buffer)
    }
}

// Public releases also carry platform-specific installation instructions.
// Preserve example headings inside Markdown fences and keep CRLF intact.
fn update_notes(body: &str) -> &str {
    // ECMAScript trim treats the BOM as whitespace but preserves NEXT LINE.
    let whitespace = |c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}');
    let mut fence: Option<&str> = None;
    let mut offset = 0;
    for line in body.split_inclusive(['\n', '\r']) {
        let text = line.trim_end_matches(['\n', '\r']);
        let left = text.trim_start_matches(' ');
        if text.len() - left.len() <= 3 {
            let marker = left
                .as_bytes()
                .first()
                .filter(|&&b| matches!(b, b'~' | b'`'))
                .map(|first| {
                    let n = left.bytes().take_while(|c| c == first).count();
                    &left[..n]
                })
                .filter(|m| m.len() >= 3);
            if let Some(open) = fence {
                if marker
                    .is_some_and(|m| m.starts_with(open) && left.trim_end_matches(whitespace) == m)
                {
                    fence = None;
                }
            } else if marker.is_some() {
                fence = marker;
            } else if let Some(heading) =
                left.strip_prefix("###").or_else(|| left.strip_prefix("##"))
                && heading.starts_with([' ', '\t'])
            {
                let heading = heading.trim_matches([' ', '\t']);
                let title = heading.trim_end_matches('#');
                if (title.len() == heading.len() || title.ends_with([' ', '\t']))
                    && title
                        .trim_end_matches([' ', '\t'])
                        .eq_ignore_ascii_case("Install or update")
                {
                    return body[..offset].trim_matches(whitespace);
                }
            }
        }
        offset += line.len();
    }
    body.trim_matches(whitespace)
}

/// Prepared off the UI thread. Dropping this before the first usable
/// window leaves the previous installation marker intact.
pub(crate) struct UpgradeNotice {
    pub show: bool,
    marker: tempfile::NamedTempFile,
}

impl UpgradeNotice {
    pub fn window_ready(self) -> Result<(), Error> {
        let path = self.marker.path().with_file_name("installed-version");
        self.marker.persist(path).map_err(|_| Error::Storage)?;
        Ok(())
    }
}

/// Run under the host's exclusive profile lock. A corrupt marker is never
/// interpreted as a fresh install or overwritten. A failed write is retryable.
pub(crate) fn upgrade_notice(
    directory: &std::path::Path,
    installed: &str,
    legacy_install: bool,
) -> Result<Option<UpgradeNotice>, Error> {
    let installed = Version::parse(installed).map_err(|_| Error::Storage)?;
    let path = directory.join("installed-version");
    let mut highest = match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() <= 128 => {
            let value = std::fs::read_to_string(&path).map_err(|_| Error::Storage)?;
            Some(Version::parse(value.trim()).map_err(|_| Error::Storage)?)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        _ => return Err(Error::Storage),
    };
    if highest
        .as_ref()
        .is_some_and(|version| version >= &installed)
    {
        return Ok(None);
    }
    let show = record_upgrade(&mut highest, &installed, legacy_install);
    let mut marker = tempfile::NamedTempFile::new_in(directory).map_err(|_| Error::Storage)?;
    writeln!(marker, "{installed}").map_err(|_| Error::Storage)?;
    marker.as_file().sync_all().map_err(|_| Error::Storage)?;
    Ok(Some(UpgradeNotice { show, marker }))
}

/// The caller stores the highest installed version. A prior saved channel
/// identifies installations from before version tracking was introduced.
pub fn record_upgrade(
    highest: &mut Option<Version>,
    installed: &Version,
    legacy_install: bool,
) -> bool {
    if highest
        .as_ref()
        .is_some_and(|previous| previous >= installed)
    {
        return false;
    }
    let show = highest.is_some() || legacy_install;
    *highest = Some(installed.clone());
    show
}

#[cfg(test)]
mod tests;
