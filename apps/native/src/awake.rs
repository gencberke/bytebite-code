//! Keep awake (resource-usage-and-keep-awake spec, GEN-44): the native host holds the platform's
//! prevent-idle-system-sleep assertion only while the saved mode wants it. On holds it always,
//! Agent while a Session is working, Off never. Neither keeps the display on.
//!
//! This is the synchronous, snapshot-driven counterpart of the Tauri host's
//! `apps/desktop/src-tauri/src/keep_awake.rs`. The policy and platform assertions are the same;
//! instead of a background engine subscription the native app calls [`Awake::sync`] with the
//! settings and snapshot it already has. There is no thread, timer or polling loop, and at most
//! one assertion is ever held. Dropping [`Awake`] (or calling [`Awake::end`]) releases it.
//!
//! Unit tests and the `acceptance` feature select an in-memory assertion backend (`fake`), so
//! tests and acceptance runs never touch real machine power settings.

use bytebite_code_contracts::{
    KEEP_AWAKE_SETTING_KEY, KeepAwakeMode, KeepAwakeState, KeepAwakeStatus, SessionSummary,
    SettingsSnapshot, Snapshot, TurnStatus,
};

#[cfg(any(test, feature = "acceptance"))]
mod fake;
#[cfg(not(any(test, feature = "acceptance")))]
mod platform;

#[cfg(any(test, feature = "acceptance"))]
use fake::Assertions as SelectedAssertions;
#[cfg(not(any(test, feature = "acceptance")))]
use platform::PlatformAssertions as SelectedAssertions;

/// The saved mode; missing, unreadable or unknown values mean Off. Matches `saved_mode` in the
/// Tauri host: the first `general.keepAwake` setting in the snapshot wins.
fn saved_mode(settings: &SettingsSnapshot) -> KeepAwakeMode {
    KeepAwakeMode::from_setting(
        settings
            .settings
            .iter()
            .find(|setting| setting.key == KEEP_AWAKE_SETTING_KEY)
            .map(|setting| &setting.value),
    )
}

/// A working Session has a latest Turn that runs or is stopping, as the sidebar shows it. A Turn
/// waiting for an approval or an answer still runs; a background task, a held queue, an armed
/// limit resume and a restart countdown have no running Turn.
fn working(session: &SessionSummary) -> bool {
    matches!(
        session.latest_turn_status,
        TurnStatus::Working | TurnStatus::Stopping
    )
}

fn any_working(snapshot: &Snapshot) -> bool {
    snapshot.sessions.iter().any(working)
}

/// The platform's assertion. Tests use a fake; the app uses IOKit's, Windows' power request or
/// logind's idle inhibitor.
trait SleepAssertions {
    type Held;
    /// Ask the system to keep the computer from idle sleep, or say why it refused.
    fn acquire(&mut self, name: &str) -> Result<Self::Held, String>;
    fn release(&mut self, held: Self::Held);
}

/// The assertion's name, as `pmset -g assertions` or `powercfg /requests` lists it.
fn assertion_name(mode: KeepAwakeMode) -> &'static str {
    match (mode, cfg!(target_os = "macos")) {
        (KeepAwakeMode::On, true) => "ByteBite Code keeps this Mac awake (On)",
        (_, true) => "ByteBite Code keeps this Mac awake (Agent)",
        (KeepAwakeMode::On, false) => "ByteBite Code keeps this computer awake (On)",
        (_, false) => "ByteBite Code keeps this computer awake (Agent)",
    }
}

/// The policy: which mode is saved, whether a Session works, and the one assertion it holds.
struct Policy<A: SleepAssertions> {
    assertions: A,
    mode: KeepAwakeMode,
    working: bool,
    held: Option<(KeepAwakeMode, A::Held)>,
    failure: Option<String>,
    revision: u32,
    ended: bool,
}

impl<A: SleepAssertions> Policy<A> {
    /// Before the saved mode is read nothing is held: a fresh install changes nothing.
    fn new(assertions: A) -> Self {
        Self {
            assertions,
            mode: KeepAwakeMode::Off,
            working: false,
            held: None,
            failure: None,
            revision: 0,
            ended: false,
        }
    }

    fn status(&self) -> KeepAwakeStatus {
        KeepAwakeStatus {
            revision: self.revision,
            mode: self.mode,
            state: match (&self.held, &self.failure) {
                (Some(_), _) => KeepAwakeState::Held,
                (None, Some(_)) => KeepAwakeState::Failed,
                (None, None) => KeepAwakeState::Inactive,
            },
            reason: self.failure.clone(),
        }
    }

    /// Both inputs at once; returns the new status when anything changed.
    fn follow(&mut self, mode: KeepAwakeMode, working: bool) -> Option<KeepAwakeStatus> {
        if self.ended || (mode == self.mode && working == self.working) {
            return None;
        }
        self.mode = mode;
        self.working = working;
        self.apply();
        self.revision = self.revision.wrapping_add(1);
        Some(self.status())
    }

    #[cfg(test)]
    fn set_mode(&mut self, mode: KeepAwakeMode) -> Option<KeepAwakeStatus> {
        self.follow(mode, self.working)
    }

    #[cfg(test)]
    fn set_working(&mut self, working: bool) -> Option<KeepAwakeStatus> {
        self.follow(self.mode, working)
    }

    /// Quit: release now and take no input after it.
    fn end(&mut self) {
        self.ended = true;
        if let Some((_, held)) = self.held.take() {
            self.assertions.release(held);
        }
    }

    /// A change of mode or working set: acquire, keep or release. A refusal is tried again at the
    /// next change, never in a loop.
    fn apply(&mut self) {
        let wanted = match self.mode {
            KeepAwakeMode::On => true,
            KeepAwakeMode::Agent => self.working,
            KeepAwakeMode::Off => false,
        };
        // The name says the mode; a mode change replaces the assertion, never holding two.
        if let Some((held_for, held)) = self.held.take() {
            if wanted && held_for == self.mode {
                self.held = Some((held_for, held));
                return;
            }
            self.assertions.release(held);
        }
        self.failure = None;
        if wanted {
            match self.assertions.acquire(assertion_name(self.mode)) {
                Ok(held) => self.held = Some((self.mode, held)),
                Err(reason) => self.failure = Some(reason),
            }
        }
    }
}

impl<A: SleepAssertions> Drop for Policy<A> {
    fn drop(&mut self) {
        self.end();
    }
}

/// The native host's Keep awake. Owned by the UI/app state; no background thread and no polling.
pub struct Awake {
    policy: Policy<SelectedAssertions>,
}

impl Awake {
    /// Reads the saved mode and working Sessions and applies them at once. With Off and no work
    /// nothing is acquired and the status stays at revision 0.
    pub fn new(settings: &SettingsSnapshot, snapshot: &Snapshot) -> Self {
        let mut awake = Self {
            policy: Policy::new(SelectedAssertions::default()),
        };
        awake.sync(settings, snapshot);
        awake
    }

    /// Applies the latest settings and snapshot synchronously. Repeating the same mode and working
    /// state does nothing (no system call, no revision bump).
    pub fn sync(&mut self, settings: &SettingsSnapshot, snapshot: &Snapshot) {
        self.policy
            .follow(saved_mode(settings), any_working(snapshot));
    }

    /// The current status for the status bar and menu.
    pub fn status(&self) -> KeepAwakeStatus {
        self.policy.status()
    }

    /// Shutdown: release any held assertion now and ignore all later `sync` calls. `Drop` calls
    /// this too, so an assertion can never outlive the value.
    pub fn end(&mut self) {
        self.policy.end();
    }

    /// Alias for [`Self::end`], for an explicit app-shutdown hook.
    pub fn shutdown(&mut self) {
        self.end();
    }

    /// Whether shutdown has released the assertion and stopped further changes.
    pub fn is_ended(&self) -> bool {
        self.policy.ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::Setting;
    use std::{cell::RefCell, collections::HashSet, rc::Rc};

    /// Records what the policy asked of the system; refuses while `refuse` holds a reason.
    #[derive(Clone, Default)]
    struct Fake {
        log: Rc<RefCell<Vec<String>>>,
        live: Rc<RefCell<HashSet<u32>>>,
        refuse: Rc<RefCell<Option<String>>>,
        next: Rc<RefCell<u32>>,
    }

    impl SleepAssertions for Fake {
        type Held = u32;
        fn acquire(&mut self, name: &str) -> Result<u32, String> {
            if let Some(reason) = self.refuse.borrow().clone() {
                self.log.borrow_mut().push(format!("refused {name}"));
                return Err(reason);
            }
            let id = {
                let mut next = self.next.borrow_mut();
                *next += 1;
                *next
            };
            self.live.borrow_mut().insert(id);
            self.log.borrow_mut().push(format!("acquire {name}"));
            Ok(id)
        }
        fn release(&mut self, held: u32) {
            assert!(self.live.borrow_mut().remove(&held), "released twice");
            self.log.borrow_mut().push("release".into());
        }
    }

    fn take(fake: &Fake) -> Vec<String> {
        std::mem::take(&mut *fake.log.borrow_mut())
    }

    fn settings(value: Option<serde_json::Value>) -> SettingsSnapshot {
        SettingsSnapshot {
            sequence: 1,
            settings: value
                .map(|value| Setting {
                    key: KEEP_AWAKE_SETTING_KEY.into(),
                    value,
                })
                .into_iter()
                .collect(),
        }
    }

    fn summary(id: &str, status: TurnStatus) -> SessionSummary {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "title": id,
            "workspace": "/w",
            "provider": "Codex",
            "providerInstance": "default",
            "providerConversationReference": null,
            "createdAtMs": 0.0,
            "lastActivityAtMs": 0.0,
            "latestTurnStatus": status,
            "latestModelSelection": { "provider": "Codex", "model": "m", "effort": null },
            "pendingRequests": 0
        }))
        .expect("a Session summary")
    }

    fn snapshot(sessions: Vec<SessionSummary>) -> Snapshot {
        serde_json::from_value(serde_json::json!({
            "providerUpdates": { "checksEnabled": false, "entries": [], "manualCommands": [] },
            "providerProfiles": [],
            "removedProviders": [],
            "restartContinuations": [],
            "epoch": "test",
            "providerChecks": [],
            "usageLimits": [],
            "commandCatalogs": [],
            "projects": [],
            "runtimeRecoveryError": null,
            "storage": null,
            "sequence": 1,
            "sessions": sessions,
            "draft": null
        }))
        .expect("a Snapshot")
    }

    #[test]
    fn no_value_an_unknown_value_or_a_missing_setting_means_off() {
        assert_eq!(saved_mode(&settings(None)), KeepAwakeMode::Off);
        assert_eq!(
            saved_mode(&settings(Some("always".into()))),
            KeepAwakeMode::Off
        );
        assert_eq!(saved_mode(&settings(Some(true.into()))), KeepAwakeMode::Off);
        assert_eq!(saved_mode(&settings(Some("on".into()))), KeepAwakeMode::On);
        assert_eq!(
            saved_mode(&settings(Some("agent".into()))),
            KeepAwakeMode::Agent
        );
    }

    #[test]
    fn off_never_acquires_and_on_holds_whatever_works() {
        let fake = Fake::default();
        let mut keep = Policy::new(fake.clone());
        assert_eq!(keep.follow(KeepAwakeMode::Off, true), Some(keep.status()));
        assert_eq!(
            keep.set_working(false).map(|s| s.state),
            Some(KeepAwakeState::Inactive)
        );
        assert!(take(&fake).is_empty(), "Off acquires nothing");

        let status = keep.set_mode(KeepAwakeMode::On).unwrap();
        assert_eq!(status.state, KeepAwakeState::Held);
        assert_eq!(
            take(&fake),
            [format!("acquire {}", assertion_name(KeepAwakeMode::On))]
        );
        keep.set_working(true);
        keep.set_working(false);
        assert!(
            take(&fake).is_empty(),
            "On holds one assertion through work"
        );

        assert_eq!(
            keep.set_mode(KeepAwakeMode::Off).unwrap().state,
            KeepAwakeState::Inactive
        );
        assert_eq!(take(&fake), ["release"]);
        assert!(fake.live.borrow().is_empty());
    }

    #[test]
    fn agent_holds_exactly_while_a_session_works() {
        let fake = Fake::default();
        let mut keep = Policy::new(fake.clone());
        keep.follow(KeepAwakeMode::Agent, false);
        assert_eq!(keep.status().state, KeepAwakeState::Inactive);
        assert!(take(&fake).is_empty());

        keep.set_working(true);
        assert_eq!(keep.status().state, KeepAwakeState::Held);
        assert_eq!(
            take(&fake),
            [format!("acquire {}", assertion_name(KeepAwakeMode::Agent))]
        );
        assert_eq!(keep.set_working(true), None, "no change, nothing asked");

        keep.set_working(false);
        assert_eq!(keep.status().state, KeepAwakeState::Inactive);
        assert_eq!(take(&fake), ["release"], "released at once when work ends");
    }

    #[test]
    fn a_mode_change_replaces_the_assertion_and_never_holds_two() {
        let fake = Fake::default();
        let mut keep = Policy::new(fake.clone());
        keep.follow(KeepAwakeMode::Agent, true);
        keep.set_mode(KeepAwakeMode::On);
        assert_eq!(
            take(&fake),
            [
                format!("acquire {}", assertion_name(KeepAwakeMode::Agent)),
                "release".into(),
                format!("acquire {}", assertion_name(KeepAwakeMode::On))
            ]
        );
        assert_eq!(fake.live.borrow().len(), 1);
    }

    #[test]
    fn a_refusal_fails_keeps_the_mode_and_is_tried_again_at_the_next_change() {
        let fake = Fake::default();
        *fake.refuse.borrow_mut() =
            Some("macOS refused the sleep assertion (kIOReturnNotPermitted).".into());
        let mut keep = Policy::new(fake.clone());
        let status = keep.follow(KeepAwakeMode::On, false).unwrap();
        assert_eq!(status.mode, KeepAwakeMode::On, "the mode stays as chosen");
        assert_eq!(status.state, KeepAwakeState::Failed);
        assert_eq!(
            status.reason.as_deref(),
            Some("macOS refused the sleep assertion (kIOReturnNotPermitted).")
        );
        assert_eq!(take(&fake).len(), 1, "one attempt, no retry loop");

        *fake.refuse.borrow_mut() = None;
        let status = keep.set_working(true).unwrap();
        assert_eq!(
            status.state,
            KeepAwakeState::Held,
            "a change of the working set tries again"
        );
        assert_eq!(status.reason, None);
    }

    #[test]
    fn quit_releases_and_no_later_change_acquires() {
        let fake = Fake::default();
        let mut keep = Policy::new(fake.clone());
        keep.follow(KeepAwakeMode::On, false);
        keep.end();
        assert!(
            fake.live.borrow().is_empty(),
            "no assertion remains after Quit"
        );
        assert_eq!(keep.set_working(true), None);
        assert_eq!(keep.set_mode(KeepAwakeMode::Agent), None);
        assert!(fake.live.borrow().is_empty());
        assert_eq!(
            take(&fake),
            [
                format!("acquire {}", assertion_name(KeepAwakeMode::On)),
                "release".into()
            ]
        );
    }

    #[test]
    fn dropping_the_policy_releases_the_held_assertion_once() {
        let fake = Fake::default();
        {
            let mut keep = Policy::new(fake.clone());
            keep.follow(KeepAwakeMode::On, false);
            assert_eq!(fake.live.borrow().len(), 1);
        }
        assert!(fake.live.borrow().is_empty(), "Drop released it");
        assert_eq!(
            take(&fake),
            [
                format!("acquire {}", assertion_name(KeepAwakeMode::On)),
                "release".into()
            ]
        );
    }

    #[test]
    fn revisions_grow_with_each_change() {
        let mut keep = Policy::new(Fake::default());
        let first = keep.follow(KeepAwakeMode::On, false).unwrap().revision;
        let second = keep.set_mode(KeepAwakeMode::Off).unwrap().revision;
        assert!(second > first);
    }

    #[test]
    fn working_follows_the_sidebar_a_waiting_turn_counts_background_work_does_not() {
        let mut waiting = summary("waiting", TurnStatus::Working);
        waiting.pending_requests = 1;
        let mut background = summary("background", TurnStatus::Completed);
        background.queue.paused = true;
        assert!(any_working(&snapshot(vec![
            waiting,
            background,
            summary("stopping", TurnStatus::Stopping),
        ])));
        assert!(any_working(&snapshot(vec![summary(
            "stopping",
            TurnStatus::Stopping
        )])));
        assert!(!any_working(&snapshot(vec![summary(
            "limited",
            TurnStatus::Failed
        )])));
        assert!(!any_working(&snapshot(vec![])));
    }

    #[test]
    fn awake_applies_initial_settings_and_snapshot() {
        let off = Awake::new(&settings(None), &snapshot(vec![]));
        assert_eq!(off.status().mode, KeepAwakeMode::Off);
        assert_eq!(off.status().state, KeepAwakeState::Inactive);
        assert_eq!(off.status().revision, 0);

        let on = Awake::new(&settings(Some("on".into())), &snapshot(vec![]));
        let status = on.status();
        assert_eq!(status.mode, KeepAwakeMode::On);
        assert_eq!(status.state, KeepAwakeState::Held);
        assert_eq!(status.revision, 1);

        let agent_idle = Awake::new(&settings(Some("agent".into())), &snapshot(vec![]));
        assert_eq!(agent_idle.status().mode, KeepAwakeMode::Agent);
        assert_eq!(agent_idle.status().state, KeepAwakeState::Inactive);

        let agent_working = Awake::new(
            &settings(Some("agent".into())),
            &snapshot(vec![summary("a", TurnStatus::Working)]),
        );
        assert_eq!(agent_working.status().state, KeepAwakeState::Held);
    }

    #[test]
    fn sync_holds_and_releases_as_settings_and_work_change() {
        let mut awake = Awake::new(&settings(None), &snapshot(vec![]));
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);

        awake.sync(&settings(Some("on".into())), &snapshot(vec![]));
        let held = awake.status();
        assert_eq!(
            (held.mode, held.state),
            (KeepAwakeMode::On, KeepAwakeState::Held)
        );
        let revision = held.revision;
        awake.sync(&settings(Some("on".into())), &snapshot(vec![]));
        assert_eq!(
            awake.status().revision,
            revision,
            "identical input asks nothing and does not bump the revision"
        );

        awake.sync(&settings(Some("agent".into())), &snapshot(vec![]));
        assert_eq!(awake.status().mode, KeepAwakeMode::Agent);
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);

        awake.sync(
            &settings(Some("agent".into())),
            &snapshot(vec![summary("working", TurnStatus::Working)]),
        );
        assert_eq!(awake.status().state, KeepAwakeState::Held);

        awake.sync(
            &settings(Some("agent".into())),
            &snapshot(vec![summary("working", TurnStatus::Completed)]),
        );
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);

        awake.sync(
            &settings(Some("agent".into())),
            &snapshot(vec![summary("stopping", TurnStatus::Stopping)]),
        );
        assert_eq!(awake.status().state, KeepAwakeState::Held);

        awake.sync(
            &settings(Some("off".into())),
            &snapshot(vec![summary("stopping", TurnStatus::Stopping)]),
        );
        assert_eq!(awake.status().mode, KeepAwakeMode::Off);
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);
    }

    #[test]
    fn end_releases_and_blocks_later_acquire() {
        let mut awake = Awake::new(&settings(Some("on".into())), &snapshot(vec![]));
        assert_eq!(awake.status().state, KeepAwakeState::Held);
        awake.end();
        assert!(awake.is_ended());
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);
        let revision = awake.status().revision;

        awake.sync(
            &settings(Some("on".into())),
            &snapshot(vec![summary("a", TurnStatus::Working)]),
        );
        assert_eq!(awake.status().state, KeepAwakeState::Inactive);
        assert_eq!(awake.status().revision, revision);
    }
}
