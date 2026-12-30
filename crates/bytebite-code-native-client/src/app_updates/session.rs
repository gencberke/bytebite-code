//! One check or verified download at a time. A channel change supersedes
//! the worker, but does not start another while a blocking read is draining.
use super::{Channel, Error, Offer, Updates, VerifiedPackage, Version};
use std::{
    io::{self, Read},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub const CHANNEL: &str = "bytebite.appUpdateChannel";

type Input = io::Result<Box<dyn Read>>;
type Install = fn(VerifiedPackage) -> Result<(), String>;

pub(super) struct Distribution {
    pub(super) releases: Updates,
    pub(super) catalog: fn() -> Input,
    pub(super) asset: fn(&Version, &str) -> Input,
    pub(super) install: Install,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Checking,
    Current,
    Available(Arc<Offer>),
    Downloading,
    Failed(&'static str),
}

pub struct AppUpdates {
    pub(super) distribution: Option<Arc<Distribution>>,
    imported: Option<Channel>,
    saved: Option<Channel>,
    phase: Phase,
    active: Option<Arc<AtomicBool>>,
}

impl Channel {
    pub fn saved(value: Option<&serde_json::Value>) -> Option<Self> {
        match value?.as_str()? {
            "stable" => Some(Self::Stable),
            "beta" => Some(Self::Beta),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }
}

impl AppUpdates {
    /// Release-mode compilation alone establishes no distribution identity.
    pub(crate) fn private(saved: Option<Channel>, imported: Option<Channel>) -> Self {
        Self {
            distribution: None,
            saved,
            imported,
            phase: Phase::Idle,
            active: None,
        }
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn observe(&mut self, saved: Option<Channel>) -> Option<Job> {
        if self.saved == saved {
            return None;
        }
        self.saved = saved;
        if let Some(cancel) = &self.active {
            cancel.store(true, Ordering::Release);
            self.phase = Phase::Checking;
            return None;
        }
        self.phase = Phase::Idle;
        self.check()
    }

    pub fn check(&mut self) -> Option<Job> {
        if self.busy() {
            return None;
        }
        let Some(distribution) = self.distribution.clone() else {
            self.phase = Phase::Failed("Install a release build to receive app updates.");
            return None;
        };
        self.phase = Phase::Checking;
        Some(self.start(distribution, None))
    }

    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Checking | Phase::Downloading)
    }

    pub fn download(&mut self, shown: &Arc<Offer>, provider_busy: bool) -> Option<Job> {
        if provider_busy {
            return None;
        }
        let Phase::Available(offer) = &self.phase else {
            return None;
        };
        if !Arc::ptr_eq(offer, shown) {
            return None;
        }
        let offer = offer.clone();
        let distribution = self.distribution.clone()?;
        self.phase = Phase::Downloading;
        Some(self.start(distribution, Some(offer)))
    }

    fn start(&mut self, distribution: Arc<Distribution>, offer: Option<Arc<Offer>>) -> Job {
        let cancel = Arc::new(AtomicBool::new(false));
        self.active = Some(cancel.clone());
        Job {
            distribution,
            channel: self.saved.or(self.imported).unwrap_or(Channel::Stable),
            offer,
            cancel,
        }
    }

    pub fn finish(&mut self, completed: Completed) -> Step {
        if !self
            .active
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(c, &completed.cancel))
        {
            return Step::Done;
        }
        self.active = None;
        if completed.cancel.load(Ordering::Acquire) {
            self.phase = Phase::Idle;
            return self.check().map_or(Step::Done, Step::Recheck);
        }
        self.phase = match completed.result {
            Ok(ResultData::Checked(None)) => Phase::Current,
            Ok(ResultData::Checked(Some(offer))) => Phase::Available(Arc::new(offer)),
            Ok(ResultData::Verified(package, install)) => {
                return Step::Restart(Restart {
                    saved: self.saved,
                    package,
                    install,
                });
            }
            Err(_) if self.phase == Phase::Downloading => {
                Phase::Failed("Could not verify this update. Check again before restarting.")
            }
            Err(_) => Phase::Failed("Could not check for app updates. Try again."),
        };
        Step::Done
    }

    pub fn restart_refused(&mut self) {
        if matches!(self.phase, Phase::Downloading) && self.active.is_none() {
            self.phase =
                Phase::Failed("Could not restart safely. Finish your work and check again.");
        }
    }
}

impl Drop for AppUpdates {
    fn drop(&mut self) {
        if let Some(cancel) = self.active.take() {
            cancel.store(true, Ordering::Release);
        }
    }
}

pub struct Job {
    distribution: Arc<Distribution>,
    channel: Channel,
    offer: Option<Arc<Offer>>,
    cancel: Arc<AtomicBool>,
}

enum ResultData {
    Checked(Option<Offer>),
    Verified(VerifiedPackage, Install),
}

pub struct Completed {
    cancel: Arc<AtomicBool>,
    result: Result<ResultData, Error>,
}

pub enum Step {
    Done,
    Recheck(Job),
    Restart(Restart),
}

impl Job {
    /// Only the background worker opens catalog and asset streams.
    pub fn run(self) -> Completed {
        let result = self.read();
        Completed {
            cancel: self.cancel,
            result,
        }
    }

    fn read(&self) -> Result<ResultData, Error> {
        super::ensure_active(&self.cancel)?;
        let distribution = &self.distribution;
        let catalog = (distribution.catalog)().map_err(|_| Error::Transfer)?;
        super::ensure_active(&self.cancel)?;
        if let Some(offer) = &self.offer {
            let package =
                distribution
                    .releases
                    .download(offer, catalog, distribution.asset, &self.cancel)?;
            Ok(ResultData::Verified(package, distribution.install))
        } else {
            distribution
                .releases
                .check(self.channel, catalog)
                .map(ResultData::Checked)
        }
    }
}

/// Only the host can consume a verified package. This handle is never cloned.
pub struct Restart {
    pub(crate) saved: Option<Channel>,
    package: VerifiedPackage,
    install: Install,
}

impl Restart {
    pub(crate) fn handoff(self, clean: bool, release: impl FnOnce() -> bool) -> Result<(), String> {
        if !clean || !release() {
            return Err("The app did not close cleanly. Reopen it to try the update again.".into());
        }
        (self.install)(self.package)
    }
}
