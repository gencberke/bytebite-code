//! Account operations run on Tokio. The foreground only holds the current
//! projection, form inputs, and a one-time code until the owner saves it.
use super::{
    controls::{actions, button, column},
    *,
};
mod setup;
use crate::remote::Status;
use bytebite_code_contracts::{
    RemoteClientAction as Client, RemoteClientResult as Reply, RemoteClientStatus,
    RemoteHostAction as Host, RemoteHostMode as Mode, RemoteHostStatus, RemotePairRequest,
};
pub(super) use bytebite_code_native_client::remote_access::Request;
use bytebite_code_native_client::remote_access::UNSAVED_ACCESS;
use gpui_component::input::InputEvent;
use setup::Stage;
pub(super) use setup::{computer_name, name_change};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Busy {
    SigningOut,
    Enrollment,
    Enabling,
    Disabling,
    Access,
    Other,
}

// Keep the decision tied to what the user saw, including which local role failed.
#[derive(Clone, PartialEq, Eq)]
enum SignOutTarget {
    Connected {
        client: Option<String>,
        host: Option<String>,
        client_origin: Option<String>,
        host_origin: Option<String>,
    },
    Blocked {
        client_issue: Option<String>,
        host_issue: Option<String>,
    },
}

impl SignOutTarget {
    fn current(status: &Status) -> Option<Self> {
        if status.signed_in() {
            Some(Self::Connected {
                client: status.client.client_id.clone(),
                host: status.host.host_id.clone(),
                client_origin: status.client.origin.clone(),
                host_origin: status.host.origin.clone(),
            })
        } else if status.client.message.is_some() || status.host.message.is_some() {
            Some(Self::Blocked {
                client_issue: status.client.message.clone(),
                host_issue: status.host.message.clone(),
            })
        } else {
            None
        }
    }

    fn matches(&self, status: Option<&Status>) -> bool {
        status.and_then(Self::current).as_ref() == Some(self)
    }
}

pub(super) struct Account {
    remote: Remote,
    pub(super) register: bool,
    server: Entity<InputState>,
    _server_events: Subscription,
    editing_server: bool,
    google_probe: Option<Task<()>>,
    google_available: Option<String>,
    stage: Option<Stage>,
    setup_allow: bool,
    setup_name: Option<(String, Entity<InputState>)>,
    name: Entity<InputState>,
    username: Entity<InputState>,
    password: Option<Entity<InputState>>,
    status: Option<Status>,
    pub(super) unsaved_access: bool,
    recovery: Option<String>,
    error: Option<String>,
    google: Option<String>,
    busy: Option<Busy>,
    window_visible: bool,
    window_active: bool,
    poll: Option<Task<()>>,
    /// When the account was last read over the network.
    client_read: Option<Instant>,
    checking_reset: bool,
    revision: u64,
    signing_out: Option<SignOutTarget>,
    pub(super) outgoing: Option<RemotePairRequest>,
    requesting: Option<u64>,
    pub(super) pairing: super::pairing::Pairing,
}

impl Account {
    pub(super) fn new(remote: Remote, window: &mut Window, cx: &mut Context<Preferences>) -> Self {
        let preset = option_env!("VITE_BYTEBITE_GATEWAY").unwrap_or_default();
        let server = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://")
                .default_value(preset)
        });
        let events = cx.subscribe(&server, |this, _, event: &InputEvent, cx| {
            if !this.account_visible() || !this.account.can_enroll() {
                return;
            }
            match event {
                InputEvent::Change => {
                    let a = &mut this.account;
                    a.google_probe = None;
                    a.google_available = None;
                    a.google = None;
                    a.password = None;
                    a.error = None;
                    cx.notify();
                }
                InputEvent::Blur => this.account.check_google(cx),
                _ => {}
            }
        });
        Self {
            remote,
            register: false,
            server,
            _server_events: events,
            editing_server: preset.is_empty(),
            google_probe: None,
            google_available: None,
            stage: None,
            setup_name: None,
            setup_allow: true,
            name: cx.new(|cx| InputState::new(window, cx).placeholder("My computer")),
            username: cx.new(|cx| InputState::new(window, cx)),
            password: None,
            status: None,
            unsaved_access: false,
            recovery: None,
            error: None,
            google: None,
            busy: None,
            window_visible: window.visibility() == WindowVisibility::Visible,
            window_active: true,
            poll: None,
            client_read: None,
            checking_reset: false,
            revision: 0,
            signing_out: None,
            outgoing: None,
            requesting: None,
            pairing: Default::default(),
        }
    }

    pub(super) fn ensure_field(&mut self, window: &mut Window, cx: &mut Context<Preferences>) {
        if self.signed_in() {
            if self.stage == Some(Stage::Name)
                && let Some(status) = &self.status
                && let Some(id) = &status.client.client_id
                && self.setup_name.is_none()
            {
                let name = computer_name(status).to_owned();
                self.setup_name = Some((
                    id.clone(),
                    cx.new(|cx| {
                        InputState::new(window, cx)
                            .placeholder("Computer name")
                            .default_value(name)
                    }),
                ));
            }
            return;
        }
        if self.can_enroll() && self.password.is_none() {
            self.password = Some(cx.new(|cx| InputState::new(window, cx).masked(true)));
        }
    }

    pub(super) fn pause(&mut self) {
        self.poll = None;
        self.checking_reset = false;
        self.google_probe = None;
        self.google_available = None;
        self.password = None;
        self.google = None;
        self.pairing = Default::default();
        self.signing_out = None;
        self.status = None;
    }

    pub(super) fn locked(&self) -> bool {
        self.recovery.is_some()
            || matches!(self.busy, Some(Busy::Enrollment | Busy::SigningOut))
            || self.checking_reset
    }

    pub(super) fn busy(&self) -> bool {
        self.busy.is_some()
    }

    fn can_enroll(&self) -> bool {
        !self.busy()
            && self.recovery.is_none()
            && self
                .status
                .as_ref()
                .is_some_and(|status| SignOutTarget::current(status).is_none())
    }

    pub(super) fn signed_in(&self) -> bool {
        self.status.as_ref().is_some_and(Status::signed_in)
    }

    pub(super) fn heading(&self) -> (&'static str, &'static str) {
        if self.recovery.is_some() {
            (
                "Your account is ready",
                "Keep your recovery code somewhere safe.",
            )
        } else if self.signed_in() {
            (
                "Your account is connected",
                "Manage your devices in Settings → Remote access.",
            )
        } else {
            (
                "Use your sessions anywhere",
                "Create an account to connect from your phone or another computer. You can skip this and work locally.",
            )
        }
    }
}

/// This computer answers without the network, so what it says stays fresh.
const HOST_READING: Duration = Duration::from_millis(2500);
/// Reads the directory and renews the leases of this account.
const CLIENT_READING: Duration = Duration::from_millis(4000);
/// A comparison code waits for the answer of another computer.
const PENDING_READING: Duration = Duration::from_millis(1400);

/// The wait before the next reading, and whether it includes the account.
fn next_reading(host: &RemoteHostStatus, pending: bool, client_age: Duration) -> (Duration, bool) {
    let interval = if pending {
        PENDING_READING
    } else {
        CLIENT_READING
    };
    let client = interval.saturating_sub(client_age);
    let host_reads = match host.mode {
        Mode::Off => false,
        Mode::Connecting => true,
        _ => host.host_id.is_some(),
    };
    if host_reads && HOST_READING < client {
        (HOST_READING, false)
    } else {
        (client, true)
    }
}

// An outgoing request needs a live lease until its comparison code expires.
// A confirmed reset must finish its identity check even when the window hides.
fn needs_background_status(reset: bool, outgoing: Option<&RemotePairRequest>) -> bool {
    reset || outgoing.is_some_and(|request| super::pairing::remaining(request) > 0)
}

// Ordinary polling needs a visible, focused window. A background exception
// still finishes its confirmed reset or outgoing pairing lease.
fn polls_status(
    visible: bool,
    active: bool,
    reset: bool,
    outgoing: Option<&RemotePairRequest>,
) -> bool {
    (visible && active) || needs_background_status(reset, outgoing)
}

fn reconcile_pairing(
    outgoing: &mut Option<RemotePairRequest>,
    client: &RemoteClientStatus,
) -> Result<(), &'static str> {
    let Some(request) = outgoing.as_ref() else {
        return Ok(());
    };
    if client.client_id.as_ref() != Some(&request.client_id) {
        // A different account must never inherit the previous comparison digits.
        *outgoing = None;
        return Ok(());
    }
    let Some(snapshot) = client.snapshot.as_ref().filter(|_| client.available) else {
        return Ok(());
    };
    // The binding records approval. Its active flag only tracks the two live leases.
    let accepted = snapshot.bindings.iter().any(|binding| {
        binding.request_id == request.request_id
            && binding.host_id == request.host_id
            && binding.client_id == request.client_id
    });
    if accepted {
        *outgoing = None;
    } else if !snapshot.pending.iter().any(|pending| {
        pending.request_id == request.request_id
            && pending.host_id == request.host_id
            && pending.client_id == request.client_id
    }) {
        *outgoing = None;
        return Err("The request was declined or expired.");
    }
    Ok(())
}

async fn open_google(url: &str, open: impl AsyncFnOnce(&str) -> Result<(), String>) -> bool {
    // The opener's error may contain the authorization URL. Only expose success.
    url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?") && open(url).await.is_ok()
}

fn valid_login(username: &str, password: &str) -> Result<(), &'static str> {
    if !(3..=32).contains(&username.len())
        || !username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err(
            "Use 3–32 letters A–Z, digits, underscores, dots or hyphens for your username.",
        );
    }
    if !(12..=256).contains(&password.len()) {
        return Err("Use a password between 12 and 256 bytes.");
    }
    Ok(())
}

impl Preferences {
    pub fn signing_out(&self) -> bool {
        self.account.busy == Some(Busy::SigningOut)
    }

    /// A quit decision covers this attempt only. Hiding Settings clears
    /// its snapshot, so ask the host about unsaved changes at quit time.
    pub fn access_quit_risk(&self, unsaved: bool) -> Option<u64> {
        (unsaved
            || matches!(
                self.account.busy,
                Some(Busy::Enabling | Busy::Disabling | Busy::Access)
            ))
        .then_some(self.account.revision)
    }

    pub(super) fn account_visible(&self) -> bool {
        self.visible
            && if self.onboarding {
                self.step == onboarding::Step::Account
            } else {
                self.page == Page::Remote
            }
    }

    pub(super) fn requesting_access(&self) -> bool {
        self.account
            .outgoing
            .as_ref()
            .is_some_and(|r| super::pairing::remaining(r) > 0)
            || self.account.requesting.is_some()
    }

    pub(super) fn pairing_status(&self) -> Option<&Status> {
        let account = &self.account;
        if !self.account_visible()
            || !account.window_visible
            || !account.window_active
            || account.busy()
            || account.locked()
            || account.pairing.refreshing
            || self.onboarding && self.setup_read_only
        {
            return None;
        }
        account.status.as_ref()
    }

    pub fn set_account_window_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        let showing = visible && !self.account.window_visible && self.account_visible();
        let foreground = visible && self.account.window_active;
        let account = &mut self.account;
        account.window_visible = visible;
        if !visible {
            account.pairing = super::pairing::Pairing::waiting(account.pairing.refreshing);
        } else if showing {
            // Also while a request runs: what hiding closed is still drawn.
            cx.notify();
        }
        if account.poll.is_some()
            && needs_background_status(account.checking_reset, account.outgoing.as_ref())
        {
            return;
        }
        if !foreground {
            account.poll = None;
        } else if self.account_visible() && !self.account.busy() {
            if self.account.signed_in() {
                self.account.status = None;
            }
            self.refresh_account_if_visible(cx);
            cx.notify();
        }
    }

    /// Losing focus must stop ordinary account polling just like hiding the
    /// window, and returning to a visible Remote access page reads at once.
    pub fn set_account_window_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.account.window_active == active {
            return;
        }
        self.account.window_active = active;
        let foreground = self.account.window_visible && active;
        if !foreground {
            if self.account.poll.is_some()
                && needs_background_status(
                    self.account.checking_reset,
                    self.account.outgoing.as_ref(),
                )
            {
                return;
            }
            self.account.poll = None;
            return;
        }
        if self.account_visible() && !self.account.busy() {
            if self.account.signed_in() {
                self.account.status = None;
            }
            self.refresh_account_if_visible(cx);
        }
        cx.notify();
    }

    pub(super) fn refresh_account_if_visible(&mut self, cx: &mut Context<Self>) {
        self.schedule_status(Duration::ZERO, None, true, cx);
    }

    fn schedule_status(
        &mut self,
        delay: Duration,
        reset: Option<SignOutTarget>,
        client: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.account_visible()
            || self.account.busy()
            || !polls_status(
                self.account.window_visible,
                self.account.window_active,
                reset.is_some(),
                self.account.outgoing.as_ref(),
            )
        {
            return;
        }
        self.account.checking_reset = reset.is_some();
        let remote = self.account.remote.clone();
        let revision = self.account.revision;
        let known = (!client)
            .then(|| Some(self.account.status.as_ref()?.client.clone()))
            .flatten();
        self.account.poll = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let client = known.is_none();
            let result = crate::remote::owned_read(async move {
                match known {
                    Some(known) => remote.settings_host_status(known).await,
                    None => remote.settings_status().await,
                }
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                if !this.account_visible() || this.account.revision != revision {
                    return;
                }
                let account = &mut this.account;
                account.poll = None;
                account.checking_reset = false;
                let now = cx.background_executor().now();
                if client {
                    account.client_read = Some(now);
                }
                // Most readings repeat the last one. A request on the page
                // counts down, and an open step can wait for this reading.
                let settled = reset.is_none()
                    && account.error.is_none()
                    && account.outgoing.is_none()
                    && account.signing_out.is_none()
                    && account.stage.is_none()
                    && account.setup_name.is_none()
                    && !account.pairing.refreshing;
                let mut repeated = false;
                match result {
                    Ok(Ok((status, unsaved))) => {
                        repeated = settled
                            && account.unsaved_access == unsaved
                            && status.host.pending.is_empty()
                            && account
                                .status
                                .as_ref()
                                .is_some_and(|last| last.same_reading(&status));
                        account.unsaved_access = unsaved;
                        // Retry can also succeed during a directory refresh.
                        // The current host state now owns the warning.
                        if account.error.as_deref() == Some(UNSAVED_ACCESS) {
                            account.error = None;
                        }
                        if let Some(target) = reset {
                            // Re-read before discarding even the in-memory drafts. A temporary
                            // status failure may already have recovered to a signed-in account.
                            if target.matches(Some(&status)) {
                                this.run_remote(Request::SignOut, cx);
                                return;
                            }
                            account.error = Some("Sign-in changed. Nothing was cleared.".into());
                        }
                        if let Err(message) =
                            reconcile_pairing(&mut account.outgoing, &status.client)
                            && account.error.is_none()
                        {
                            account.error = Some(message.into());
                        }
                        if SignOutTarget::current(&status).is_some() {
                            account.google_probe = None;
                            account.google_available = None;
                            account.google = None;
                            account.password = None;
                            if account
                                .setup_name
                                .as_ref()
                                .is_some_and(|(id, _)| Some(id) != status.client.client_id.as_ref())
                            {
                                account.stage = None;
                                account.setup_name = None;
                            }
                        } else if account.status.is_none()
                            && !account.editing_server
                            && account.google.is_none()
                        {
                            account.check_google(cx);
                        }
                        account.status = Some(status);
                    }
                    Ok(Err(message)) => {
                        account.error = Some(message);
                        account.status = None;
                    }
                    Err(_) => {
                        account.error =
                            Some("Could not read remote access on this computer.".into());
                        account.status = None;
                    }
                }
                account.pairing.reconcile(account.status.as_ref());
                if account
                    .signing_out
                    .as_ref()
                    .is_some_and(|target| !target.matches(account.status.as_ref()))
                {
                    account.signing_out = None;
                }
                if account.signed_in() {
                    let age = account
                        .client_read
                        .map_or(Duration::MAX, |read| now.saturating_duration_since(read));
                    let pending = account.outgoing.is_some();
                    let next = account
                        .status
                        .as_ref()
                        .map(|status| next_reading(&status.host, pending, age));
                    if let Some((wait, client)) = next {
                        this.schedule_status(wait, None, client, cx);
                    }
                }
                if !repeated || this.account.error.is_some() {
                    cx.notify();
                }
            });
        }));
    }

    pub(super) fn run_remote(&mut self, request: Request, cx: &mut Context<Self>) {
        let account = &mut self.account;
        let busy = match &request {
            Request::SignOut => Busy::SigningOut,
            Request::Incoming(Host::Allow | Host::Resume) => Busy::Enabling,
            Request::Incoming(Host::Disable) => Busy::Disabling,
            Request::Decision(..)
            | Request::RetryAccessSave
            | Request::ForgetDevice { .. }
            | Request::Outgoing(Client::Rename { .. }) => Busy::Access,
            Request::Incoming(Host::SetSessionControls { .. } | Host::Revoke { .. }) => {
                Busy::Access
            }
            Request::Setup { .. } => Busy::Enrollment,
            Request::Outgoing(Client::Enable { .. } | Client::GoogleEnable { .. }) => {
                Busy::Enrollment
            }
            _ => Busy::Other,
        };
        if account.recovery.is_some()
            || account.busy()
                && !(busy == Busy::Disabling
                    && account.busy != Some(Busy::Disabling)
                    && account.busy != Some(Busy::Enrollment)
                    && account.busy != Some(Busy::SigningOut))
        {
            return;
        }
        account.google_probe = None;
        let deciding = matches!(request, Request::Decision(..));
        let refreshing = account.pairing.refreshing
            || busy == Busy::Access
            || matches!(request, Request::Outgoing(Client::Request { .. }));
        // Retain the connection switch so Disable can preempt a slow decision.
        // Withhold only the device actions until a fresh reading arrives.
        if deciding {
            // The prompt may have interrupted another device edit. Resume it
            // only if the next directory still lists exactly the same target.
            account.pairing.refreshing = true;
        } else {
            account.signing_out = None;
            account.pairing = super::pairing::Pairing::waiting(refreshing);
        }
        // Report uncertainty on the superseding action. A stale reply must
        // never publish into a later account or overwrite a newer failure.
        account.error = (busy == Busy::Disabling && account.busy == Some(Busy::Access)).then(||
            "A device permission change was in progress. Check Your devices before allowing connections again.".into()
        );
        account.busy = Some(busy);
        account.revision = account.revision.wrapping_add(1);
        account.poll = None;
        account.checking_reset = false;
        let revision = account.revision;
        let remote = account.remote.clone();
        if busy == Busy::SigningOut {
            cx.emit(PreferencesEvent::SigningOut);
            account.stage = None;
            account.setup_name = None;
            account.password = None;
            account.google_available = None;
            account.google = None;
            account.outgoing = None;
            account.requesting = None;
            account.status = None;
        }
        if matches!(request, Request::Outgoing(Client::Request { .. })) {
            account.outgoing = None;
            account.requesting = Some(revision);
        }
        let setup = matches!(request, Request::Setup { .. });
        let google_begin = matches!(request, Request::Outgoing(Client::GoogleBegin { .. }));
        let google_finish = matches!(request, Request::Outgoing(Client::GoogleEnable { .. }));
        let task = request.submit(remote);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            // Keep the form busy and cancellable until the system accepts the launch.
            let google_opened = if google_begin
                && let Ok(Ok(Reply::GoogleAuthorization { url, .. })) = &result
                && this
                    .update(cx, |this, cx| {
                        let account = &this.account;
                        account.revision == revision
                            && this.account_visible()
                            && account.window_visible
                            && account.google.is_some()
                            && account.google == account.server_origin(cx)
                    })
                    .unwrap_or(false)
            {
                open_google(url, crate::browser::open).await
            } else {
                false
            };
            let _ =
                this.update(cx, |this, cx| {
                    let visible = this.account_visible();
                    let account = &mut this.account;
                    // Disable can overtake a request for access in the other
                    // direction. Keep its own comparison digits, never its busy
                    // state or errors. Sign-out and a newer request retire it.
                    let completing_request = account.requesting == Some(revision);
                    if completing_request {
                        account.requesting = None;
                        if let Ok(Ok(Reply::Pending { request })) = &result {
                            account.outgoing = Some(request.clone());
                        }
                    }
                    if account.revision != revision {
                        if completing_request {
                            this.refresh_account_if_visible(cx);
                            cx.notify();
                        }
                        return;
                    }
                    account.busy = None;
                    if busy == Busy::Disabling {
                        // The old projection can still say Online while a slow
                        // outgoing request holds the client status queue.
                        account.status = None;
                    }
                    if google_begin && account.google.is_none() {
                        this.refresh_account_if_visible(cx);
                        cx.notify();
                        return;
                    }
                    if google_finish
                        || (google_begin
                            && !matches!(&result, Ok(Ok(Reply::GoogleAuthorization { .. }))))
                    {
                        account.google = None;
                        account.password = None;
                    }
                    match result {
                        Ok(Ok(Reply::Enabled { recovery_code })) => {
                            account.google = None;
                            account.recovery = recovery_code;
                            account.password = None;
                            account.google_available = None;
                            account.status = None;
                            account.stage = Some(Stage::Name);
                            account.setup_name = None;
                            account.setup_allow = true;
                        }
                        Ok(Ok(Reply::RegistrationIncomplete {
                            recovery_code,
                            message,
                        })) => {
                            account.recovery = Some(recovery_code);
                            account.register = false;
                            account.error = Some(message);
                        }
                        Ok(Ok(Reply::GoogleAuthorization { .. }))
                            if !google_opened
                                || !visible
                                || account.google != account.server_origin(cx) =>
                        {
                            if visible && account.google.is_some() {
                                account.error = Some("Could not open Google sign-in.".into());
                            }
                            account.google = None;
                            account.password = None;
                        }
                        Ok(Ok(Reply::Ok)) if setup => {
                            account.stage = Some(Stage::Add);
                            account.status = None;
                        }
                        Ok(Ok(_)) => (),
                        Ok(Err(message)) => account.error = Some(message),
                        Err(_) => account.error = Some(
                            "The request was interrupted. Check its result before trying again."
                                .into(),
                        ),
                    }
                    if deciding {
                        this.incoming.finish(account.error.take());
                    }
                    this.refresh_account_if_visible(cx);
                    cx.notify();
                });
        })
        .detach();
        cx.notify();
    }

    fn enroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.account_visible() || !self.account.can_enroll() {
            return;
        }
        let account = &mut self.account;
        let Some(secret) = account.password.as_ref() else {
            return;
        };
        let password = secret.read(cx).value().to_string();
        let typed = account.name.read(cx).value();
        let label = if !self.onboarding || typed.trim().is_empty() {
            account
                .status
                .as_ref()
                .and_then(|s| s.client.suggested_label.clone())
                .unwrap_or_else(|| "My computer".into())
        } else {
            typed.trim().to_owned()
        };
        let action = if let Some(origin) = &account.google {
            if account.server_origin(cx).as_ref() != Some(origin) {
                account.google = None;
                account.password = None;
                account.error = Some("The server changed. Sign in again.".into());
                cx.notify();
                return;
            }
            if password.len() != 8 || !password.bytes().all(|b| b.is_ascii_digit()) {
                account.error = Some("Enter the 8-digit code from your browser.".into());
                cx.notify();
                return;
            }
            Client::GoogleEnable {
                origin: origin.clone(),
                label,
                code: password,
            }
        } else {
            let username = account.username.read(cx).value().trim().to_owned();
            if let Err(error) = valid_login(&username, &password) {
                account.error = Some(error.into());
                cx.notify();
                return;
            }
            Client::Enable {
                origin: account.server.read(cx).value().trim().to_owned(),
                label,
                username,
                password,
                register: account.register,
            }
        };
        secret.update(cx, |field, cx| field.set_value("", window, cx));
        self.run_remote(Request::Outgoing(action), cx);
    }

    fn enrollment(&self, cx: &Context<Self>) -> Div {
        let a = &self.account;
        let busy = a.busy();
        let google = a.google.is_some();
        let field = |label: &'static str, state: &Entity<InputState>| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().line_height(px(20.)).child(label))
                .child(Input::new(state).disabled(busy))
        };
        let mut form = if self.onboarding {
            self.card(cx).gap_3().p_4()
        } else {
            div().flex().flex_col().gap_3()
        };
        if a.editing_server {
            form = form.child(field("Server address", &a.server));
        } else {
            form = form.child(
                actions()
                    .child(self.note(a.server.read(cx).value(), cx).truncate())
                    .child(
                        button("edit-server", "Change server", cx, |this, _, cx| {
                            this.account.editing_server = true;
                            cx.notify();
                        })
                        .ghost()
                        .disabled(busy),
                    ),
            );
        }
        if !google {
            form = form.child(field("Username", &a.username));
        }
        if google && busy {
            form = form.child(if a.busy == Some(Busy::Enrollment) {
                "Verifying your Google code…"
            } else {
                "Opening Google in your browser…"
            });
        } else if let Some(secret) = &a.password {
            form = form.child(field(
                if google {
                    "Enter the 8-digit code from your browser"
                } else {
                    "Password"
                },
                secret,
            ));
        }
        if a.register && !google {
            form = form.child(self.note("At least 12 characters", cx));
        }
        let suggested = a
            .status
            .as_ref()
            .and_then(|s| s.client.suggested_label.as_deref())
            .unwrap_or("My computer");
        if self.onboarding {
            form = form
                .child(field("Computer name", &a.name))
                .child(self.note(format!("Leave blank to use {suggested}."), cx));
        }
        let primary = if busy {
            if a.register {
                "Creating account…"
            } else {
                "Signing in…"
            }
        } else if a.register {
            "Create account"
        } else {
            "Sign in"
        };
        let mut links = actions().child(
            button("enroll", primary, cx, |this, window, cx| {
                this.enroll(window, cx)
            })
            .primary()
            .h(px(32.))
            .disabled(busy),
        );
        let switch = if google {
            "Cancel Google sign-in"
        } else if a.register {
            "I have an account"
        } else {
            "Create an account"
        };
        links = links.child(
            button("change-enrollment", switch, cx, |this, _, cx| {
                let a = &mut this.account;
                if a.google.take().is_none() {
                    a.register = !a.register;
                }
                a.error = None;
                a.password = None;
                cx.notify();
            })
            .ghost()
            .disabled(busy && !(google && a.busy == Some(Busy::Other))),
        );
        if !a.register
            && !google
            && a.google_available.is_some()
            && a.google_available == a.server_origin(cx)
        {
            links = links.child(
                button("google-begin", "Continue with Google", cx, |this, _, cx| {
                    let Some(origin) = this
                        .account
                        .server_origin(cx)
                        .filter(|o| Some(o) == this.account.google_available.as_ref())
                    else {
                        return;
                    };
                    if !this.account_visible()
                        || !this.account.can_enroll()
                        || this.account.register
                    {
                        return;
                    }
                    this.account.google = Some(origin.clone());
                    this.account.password = None;
                    this.run_remote(Request::Outgoing(Client::GoogleBegin { origin }), cx);
                })
                .disabled(busy),
            );
        }
        form.child(links).when(
            !a.register && (google || a.google_available.is_some()),
            |form| {
                form.child(self.note(
                    "Use an existing account linked to Google in your browser.",
                    cx,
                ))
            },
        )
    }

    fn sign_out_card(&self, status: &Status, target: SignOutTarget, cx: &Context<Self>) -> Div {
        let blocked = matches!(target, SignOutTarget::Blocked { .. });
        let label = if blocked {
            "Clear saved sign-in"
        } else {
            "Sign out"
        };
        let pending = self.account.signing_out.as_ref() == Some(&target);
        let begin = target.clone();
        let button_start = button("begin-sign-out", label, cx, move |this, _, cx| {
            if this.account_visible()
                && !this.account.busy()
                && begin.matches(this.account.status.as_ref())
            {
                this.account.pairing.cancel_identity();
                this.account.signing_out = Some(begin.clone());
                cx.notify();
            }
        })
        .disabled(self.account.busy() || pending);
        let mut card = if blocked {
            self.card(cx).child(
                actions()
                    .px_4()
                    .py_3()
                    .child(
                        button("retry-saved-sign-in", "Try again", cx, |this, _, cx| {
                            if !this.account_visible() || this.account.busy() {
                                return;
                            }
                            this.account.signing_out = None;
                            this.account.error = None;
                            this.account.status = None;
                            this.refresh_account_if_visible(cx);
                            cx.notify();
                        })
                        .disabled(self.account.busy()),
                    )
                    .child(button_start),
            )
        } else {
            let username = status
                .client
                .username
                .as_deref()
                .or(status.host.username.as_deref())
                .unwrap_or("Signed in");
            let card = self.card(cx).child(self.row(
                computer_name(status).to_owned(),
                username,
                button_start.ghost(),
                cx,
            ));
            if pending || self.onboarding {
                card
            } else {
                self.computer_identity(card, status, cx)
            }
        };
        if pending {
            let question = if blocked {
                "Clear saved sign-in on this computer?"
            } else {
                "Sign out on this computer?"
            };
            card = card.child(self.row(
                question,
                "Connections will end. Remote drafts, attachments and queue edits on this computer will be deleted.",
                actions()
                    .child(button("cancel-sign-out", "Cancel", cx, |this, _, cx| {
                        this.account.signing_out = None;
                        cx.notify();
                    }).ghost())
                    .child(button("confirm-sign-out", label, cx, move |this, _, cx| {
                        if !this.account_visible() || this.account.busy() || this.account.recovery.is_some()
                            || this.account.signing_out.as_ref() != Some(&target)
                            || !target.matches(this.account.status.as_ref()) {
                            return;
                        }
                        this.account.signing_out = None;
                        if blocked {
                            this.account.status = None;
                            this.account.error = None;
                            this.schedule_status(Duration::ZERO, Some(target.clone()), true, cx);
                            cx.notify();
                        } else {
                            this.run_remote(Request::SignOut, cx);
                        }
                    }).danger().disabled(self.account.busy())),
             cx));
        }
        card
    }

    pub(super) fn remote_page(&self, cx: &Context<Self>) -> Div {
        let a = &self.account;
        let mut page = column().gap_3();
        let retry = a.unsaved_access && a.status.is_some();
        let separate_error = |message: &&String| !retry || message.as_str() != UNSAVED_ACCESS;
        if retry {
            page = page.child(
                actions().child(self.error(UNSAVED_ACCESS, cx)).child(
                    super::pairing::decision_button(
                        "retry-access-save",
                        "Retry saving",
                        cx,
                        |this, cx| {
                            if this.account.unsaved_access && this.account_visible() {
                                this.run_remote(Request::RetryAccessSave, cx)
                            }
                        },
                    )
                    .disabled(a.busy())
                    .map(|button| {
                        #[cfg(feature = "driver")]
                        let button = button.key_context("DriverAccessRetry");
                        button
                    }),
                ),
            );
        }
        if let Some(message) = a.error.as_ref().filter(separate_error) {
            page = page.child(self.error(message.clone(), cx));
        }
        if let Some(code) = &a.recovery {
            return page.child(
                self.card(cx)
                    .p_4()
                    .gap_3()
                    .child("Save your recovery code. It will only be shown once.")
                    .child(
                        div()
                            .bg(Palette::current(cx).code)
                            .rounded_md()
                            .p_3()
                            .child(code.clone()),
                    )
                    .child(
                        actions()
                            .child(button("copy-code", "Copy code", cx, |this, _, cx| {
                                if let Some(code) = &this.account.recovery {
                                    crate::clipboard::write(code.clone(), cx);
                                }
                            }))
                            .child(
                                button("saved-code", "I saved it", cx, |this, _, cx| {
                                    this.account.recovery = None;
                                    cx.notify();
                                })
                                .primary(),
                            ),
                    ),
            );
        }
        let Some(status) = &a.status else {
            return if a.error.is_some() {
                page.child(
                    actions().child(button("retry-account", "Retry", cx, |this, _, cx| {
                        this.account.error = None;
                        this.refresh_account_if_visible(cx)
                    })),
                )
            } else {
                page.child(
                    self.section(
                        "This computer",
                        self.card(cx)
                            .child(self.note("Checking your devices…", cx).px_4().py_3()),
                        cx,
                    ),
                )
            };
        };
        if let Some(message) = status
            .client
            .message
            .as_ref()
            .or(status.host.message.as_ref())
            .filter(separate_error)
        {
            page = page.child(self.error(message.clone(), cx));
        }
        let Some(target) = SignOutTarget::current(status) else {
            return if self.onboarding {
                page.child(self.enrollment(cx))
            } else {
                page.child(self.setup(status, Stage::SignIn, cx))
            };
        };
        if matches!(target, SignOutTarget::Blocked { .. }) {
            return page.child(self.sign_out_card(status, target, cx));
        }
        if !self.onboarding
            && status.client.client_id.is_some()
            && let Some(stage) = a.stage
        {
            page = page.child(self.setup(status, stage, cx));
            return if stage == Stage::Add {
                self.devices(page, status, false, cx)
            } else {
                page
            };
        }
        let host = &status.host;
        let allowed = a.busy == Some(Busy::Enabling)
            || (host.host_id.is_some()
                && !matches!(host.mode, Mode::Off)
                && a.busy != Some(Busy::Disabling));
        let mode = match host.mode {
            Mode::Online => format!("Online · {} connected", host.connected.len()),
            Mode::Connecting => "Connecting…".to_owned(),
            Mode::Unavailable => "Not reachable · Trying again".to_owned(),
            Mode::Off => "Connections off".to_owned(),
        };
        let mut account = self.sign_out_card(status, target, cx);
        let change = status.access(!allowed);
        account = account.child(
            self.row(
                "Allow connections to this computer",
                &mode,
                self.switch(
                    "allow-connections",
                    "Allow connections to this computer",
                    allowed,
                )
                .small()
                .disabled(a.busy() && (!allowed || a.busy == Some(Busy::Disabling)))
                .on_change(cx.listener(move |this, _, _, cx| {
                    this.run_remote(Request::Incoming(change.clone()), cx)
                })),
                cx,
            ),
        );
        if !self.onboarding {
            account = self.login_control(account, cx);
        }
        page = page.child(self.section("This computer", account, cx));
        self.devices(page, status, !self.onboarding, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::RemoteScope;

    #[tokio::test]
    async fn google_browser_failure_requires_an_explicit_retry() {
        let url = "https://accounts.google.com/o/oauth2/v2/auth?state=test";
        let mut attempts = 0;
        let mut open = async |_: &str| {
            attempts += 1;
            if attempts == 1 {
                Err("system launch failed".to_owned())
            } else {
                Ok(())
            }
        };
        assert!(!open_google("https://example.invalid/", &mut open).await);
        assert!(!open_google(url, &mut open).await);
        assert!(open_google(url, &mut open).await);
        assert_eq!(attempts, 2);
    }

    fn signed_out() -> Status {
        Status {
            client: Default::default(),
            host: bytebite_code_contracts::RemoteHostStatus {
                mode: Mode::Off,
                message: None,
                origin: None,
                label: None,
                username: None,
                host_id: None,
                grants: vec![],
                connected: vec![],
                devices: vec![],
                pending: vec![],
                activity: vec![],
                pending_revocations: 0,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn the_account_is_read_less_often_than_this_computer() {
        let mut host = signed_out().host;
        host.mode = Mode::Online;
        host.host_id = Some("host".into());
        let ms = Duration::from_millis;
        assert_eq!(next_reading(&host, false, ms(0)), (ms(2500), false));
        assert_eq!(next_reading(&host, false, ms(2500)), (ms(1500), true));
        assert_eq!(next_reading(&host, true, ms(0)), (ms(1400), true));
        assert_eq!(next_reading(&host, false, Duration::MAX), (ms(0), true));
        // Without incoming access this computer has nothing new to say.
        host.mode = Mode::Off;
        assert_eq!(next_reading(&host, false, ms(0)), (ms(4000), true));
    }

    #[::core::prelude::v1::test]
    fn clear_saved_sign_in_requires_the_same_blocked_record_after_refresh() {
        let mut status = signed_out();
        assert!(SignOutTarget::current(&status).is_none());
        status.client.message = Some("Cannot read saved sign-in".into());
        let reset = SignOutTarget::current(&status).unwrap();
        assert!(matches!(reset, SignOutTarget::Blocked { .. }));
        assert!(reset.matches(Some(&status)));
        assert!(!reset.matches(None));

        status.host.message = status.client.message.take();
        let host_reset = SignOutTarget::current(&status).unwrap();
        assert!(matches!(host_reset, SignOutTarget::Blocked { .. }));
        assert!(!reset.matches(Some(&status)));
        status.host.message = None;
        assert!(!host_reset.matches(Some(&status)));
    }

    #[::core::prelude::v1::test]
    fn offline_accounts_never_inherit_a_reset_or_another_accounts_confirmation() {
        let mut status = signed_out();
        status.client.message = Some("Gateway unavailable".into());
        let reset = SignOutTarget::current(&status).unwrap();
        status.client.client_id = Some("first".into());
        let first = SignOutTarget::current(&status).unwrap();
        assert!(matches!(first, SignOutTarget::Connected { .. }));
        assert!(!reset.matches(Some(&status)));
        status.client.client_id = Some("second".into());
        assert!(!first.matches(Some(&status)));
        status.client.client_id = None;
        status.host.host_id = Some("host".into());
        assert!(!reset.matches(Some(&status)));
        assert!(matches!(
            SignOutTarget::current(&status),
            Some(SignOutTarget::Connected { .. })
        ));
        status.host.host_id = None;
        assert!(!first.matches(Some(&status)));
    }

    #[::core::prelude::v1::test]
    fn hidden_account_only_checks_a_confirmed_reset_or_unexpired_pairing() {
        assert!(!needs_background_status(false, None));
        assert!(needs_background_status(true, None));
        let mut request = RemotePairRequest {
            request_id: "pair".into(),
            client_id: "client".into(),
            host_id: "host".into(),
            label: "Desktop".into(),
            digits: "123456".into(),
            scopes: vec![RemoteScope::Read],
            expires_at_ms: u64::MAX,
        };
        assert!(needs_background_status(false, Some(&request)));
        request.expires_at_ms = 0;
        assert!(!needs_background_status(false, Some(&request)));
    }

    #[::core::prelude::v1::test]
    fn inactive_account_stops_ordinary_polling_but_keeps_background_exceptions() {
        assert!(polls_status(true, true, false, None));
        assert!(!polls_status(true, false, false, None));
        assert!(!polls_status(false, true, false, None));
        assert!(!polls_status(false, false, false, None));
        assert!(polls_status(true, false, true, None));
        let mut request = RemotePairRequest {
            request_id: "pair".into(),
            client_id: "client".into(),
            host_id: "host".into(),
            label: "Desktop".into(),
            digits: "123456".into(),
            scopes: vec![RemoteScope::Read],
            expires_at_ms: u64::MAX,
        };
        assert!(polls_status(true, false, false, Some(&request)));
        request.expires_at_ms = 0;
        assert!(!polls_status(true, false, false, Some(&request)));
    }

    #[::core::prelude::v1::test]
    fn approval_survives_expired_leases_without_accepting_an_unrelated_binding() {
        use bytebite_code_contracts::{RemoteDirectoryBinding, RemoteDirectorySnapshot};
        let request = RemotePairRequest {
            request_id: "pair".into(),
            client_id: "client".into(),
            host_id: "host".into(),
            label: "Desktop".into(),
            digits: "123456".into(),
            scopes: vec![RemoteScope::Read],
            expires_at_ms: 1,
        };
        let binding = RemoteDirectoryBinding {
            request_id: request.request_id.clone(),
            client_id: request.client_id.clone(),
            host_id: request.host_id.clone(),
            scopes: request.scopes.clone(),
            active: false,
        };
        let mut client = RemoteClientStatus {
            client_id: Some(request.client_id.clone()),
            snapshot: Some(RemoteDirectorySnapshot {
                account_id: "owner".into(),
                username: "user".into(),
                devices: vec![],
                pending: vec![],
                bindings: vec![binding.clone()],
                version: 1,
                language: "en".into(),
                theme: "system".into(),
                lease_until_ms: 0,
            }),
            ..Default::default()
        };
        let mut outgoing = Some(request.clone());
        assert!(reconcile_pairing(&mut outgoing, &client).is_ok());
        assert!(outgoing.is_some());
        client.available = true;
        assert!(reconcile_pairing(&mut outgoing, &client).is_ok());
        assert!(outgoing.is_none());

        for unrelated in [
            RemoteDirectoryBinding {
                host_id: "other".into(),
                ..binding.clone()
            },
            RemoteDirectoryBinding {
                client_id: "other".into(),
                ..binding.clone()
            },
            RemoteDirectoryBinding {
                request_id: "other".into(),
                ..binding
            },
        ] {
            outgoing = Some(request.clone());
            client.snapshot.as_mut().unwrap().bindings[0] = unrelated;
            assert!(reconcile_pairing(&mut outgoing, &client).is_err());
            assert!(outgoing.is_none());
        }
        client
            .snapshot
            .as_mut()
            .unwrap()
            .pending
            .push(request.clone());
        outgoing = Some(request);
        assert!(reconcile_pairing(&mut outgoing, &client).is_ok());
        assert!(outgoing.is_some());
        client.client_id = Some("different-client".into());
        assert!(reconcile_pairing(&mut outgoing, &client).is_ok());
        assert!(outgoing.is_none());
    }

    #[::core::prelude::v1::test]
    fn invalid_credentials_never_enter_the_account_request() {
        assert!(valid_login("ab", "password-value").is_err());
        assert!(valid_login("account/name", "password-value").is_err());
        assert!(valid_login("valid.name", "too short").is_err());
        assert!(valid_login("valid.name", &"x".repeat(257)).is_err());
        assert!(valid_login("valid.name", "password-value").is_ok());
    }
}
