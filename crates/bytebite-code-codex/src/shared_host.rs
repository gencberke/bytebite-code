//! One Codex JSON-RPC connection multiplexed by owned conversation.
use crate::{
    AttachedRuntime, ModePolicy, default_modes, mcp_approval, runtime::Runtime,
    usage_limits::RateLimits,
};
use async_trait::async_trait;
use bytebite_code_provider::{
    ProviderRuntime, ResponsePermit, RuntimeGeneration, RuntimeLaunch, SteerPermit,
    execution::{AttachmentClose, PromptGuard, PromptReadiness, SharedProviderRuntime},
    protocol::ProviderEvent,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    future::{Future, pending},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    time::{Instant, sleep_until},
};

const FRAME_COUNT: usize = 2048;
const MAX_REQUESTS: usize = 128;
const MAILBOX_BYTES: usize = 32 * 1024 * 1024;
const RPC_EXPIRY: Duration = Duration::from_secs(30);
const RELEASE_DEADLINE: Duration = Duration::from_secs(15);

type Reply<T> = oneshot::Sender<Result<T, String>>;
type AttachmentId = RuntimeGeneration;

#[derive(Clone)]
enum Status {
    Running,
    Exited {
        message: String,
        detail: Option<String>,
    },
    Closed {
        cleanup: Result<(), String>,
        message: String,
        detail: Option<String>,
        lost: bool,
    },
}

pub(crate) enum WritePermit {
    Answer(ResponsePermit),
    Steer(SteerPermit),
    Prepare(PromptGuard),
    Prompt(PromptGuard),
}

impl WritePermit {
    pub fn claim(self) -> Result<bool, String> {
        match self {
            Self::Answer(permit) => Ok(permit.try_submit()),
            Self::Steer(permit) => Ok(permit.try_submit()),
            Self::Prepare(guard) => Ok(guard() != PromptReadiness::ProviderChanged),
            Self::Prompt(guard) => match guard() {
                PromptReadiness::Ready => Ok(true),
                PromptReadiness::Stopped => Ok(false),
                PromptReadiness::ProviderChanged => Err(
                    "The provider changed before this turn could start. Send the message again."
                        .into(),
                ),
            },
        }
    }
}

struct Frame {
    message: Value,
    bytes: usize,
    _space: OwnedSemaphorePermit,
}

enum Command {
    Register {
        owner: AttachmentId,
        reference: Option<String>,
        frames: mpsc::Sender<Frame>,
        failed: watch::Sender<Option<String>>,
        reply: Reply<()>,
    },
    Write {
        owner: AttachmentId,
        message: Value,
        synchronous: bool,
        permit: Option<WritePermit>,
        reply: Reply<Option<String>>,
    },
    Release {
        owner: AttachmentId,
        has_tasks: bool,
        reply: Reply<()>,
    },
}

pub(crate) struct Endpoint {
    owner: AttachmentId,
    commands: mpsc::Sender<Command>,
    frames: mpsc::Receiver<Frame>,
    failed: watch::Receiver<Option<String>>,
    status: watch::Receiver<Status>,
    rate_limits: RateLimits,
    dropped: Arc<Notify>,
}

/// An attachment dropped without a release is released by its host.
impl Drop for Endpoint {
    fn drop(&mut self) {
        // Closed first, so the host finds the route abandoned.
        self.frames.close();
        self.dropped.notify_one();
    }
}

impl Endpoint {
    pub fn rate_limits(&self) -> RateLimits {
        self.rate_limits.clone()
    }

    pub async fn write(
        &self,
        message: Value,
        synchronous: bool,
        permit: Option<WritePermit>,
    ) -> Result<Option<String>, String> {
        self.call(|reply| Command::Write {
            owner: self.owner,
            message,
            synchronous,
            permit,
            reply,
        })
        .await
    }

    async fn call<T>(&self, command: impl FnOnce(Reply<T>) -> Command) -> Result<T, String> {
        let (reply, receive) = oneshot::channel();
        if self.commands.send(command(reply)).await.is_err() {
            return Err(self.exit_message());
        }
        receive.await.unwrap_or_else(|_| Err(self.exit_message()))
    }

    pub async fn read(&mut self) -> Result<(Value, usize), String> {
        if let Some(error) = self.failed.borrow().clone() {
            return Err(error);
        }
        let frame = tokio::select! {
            biased;
            message = self.frames.recv() => message,
            _ = async {
                let _ = self.failed.wait_for(Option::is_some).await;
            } => None,
        };
        frame
            .map(|frame| (frame.message, frame.bytes))
            .ok_or_else(|| self.exit_message())
    }

    pub fn try_read(&mut self) -> Option<(Value, usize)> {
        self.frames
            .try_recv()
            .ok()
            .map(|frame| (frame.message, frame.bytes))
    }

    pub async fn release(self, has_tasks: bool) -> Result<AttachmentClose, String> {
        let result = self
            .call(|reply| Command::Release {
                owner: self.owner,
                has_tasks,
                reply,
            })
            .await;
        if result.is_err() && self.commands.is_closed() {
            return wait_closed(self.status.clone()).await;
        }
        result.map(|()| {
            if self.failed.borrow().is_some() {
                AttachmentClose::RuntimeLost
            } else {
                AttachmentClose::Released
            }
        })
    }

    pub async fn failure_detail(&mut self) -> Option<String> {
        if !self.commands.is_closed() {
            return None;
        }
        let _ = self
            .status
            .wait_for(|status| !matches!(status, Status::Running))
            .await;
        match self.status.borrow().clone() {
            Status::Exited { detail, .. } | Status::Closed { detail, .. } => detail,
            _ => None,
        }
    }

    fn exit_message(&self) -> String {
        self.failed
            .borrow()
            .clone()
            .unwrap_or_else(|| match &*self.status.borrow() {
                Status::Exited { message, .. } | Status::Closed { message, .. } => message.clone(),
                _ => "Codex runtime closed".into(),
            })
    }
}

async fn wait_closed(mut status: watch::Receiver<Status>) -> Result<AttachmentClose, String> {
    match status
        .wait_for(|status| matches!(status, Status::Closed { .. }))
        .await
    {
        Ok(status) => match &*status {
            Status::Closed { cleanup, lost, .. } => cleanup.clone().map(|()| {
                if *lost {
                    AttachmentClose::RuntimeLost
                } else {
                    AttachmentClose::Released
                }
            }),
            _ => unreachable!("status predicate"),
        },
        Err(_) => Err("Codex runtime cleanup did not finish".into()),
    }
}

pub(crate) struct Host {
    commands: mpsc::Sender<Command>,
    status: watch::Receiver<Status>,
    stop: watch::Sender<bool>,
    version: String,
    rate_limits: RateLimits,
    /// Told whenever an attachment's endpoint is dropped.
    dropped: Arc<Notify>,
    /// Every thread's agent endpoint connection comes from this process.
    root: bytebite_code_provider::RootProcess,
}

impl Host {
    pub fn start(runtime: Runtime, version: String) -> Self {
        let (commands, receive) = mpsc::channel(64);
        let (stop, closing) = watch::channel(false);
        let (status, current) = watch::channel(Status::Running);
        let rate_limits = RateLimits::default();
        let dropped = Arc::new(Notify::new());
        let root = runtime.root_process();
        tokio::spawn(serve(
            runtime,
            receive,
            closing,
            status,
            rate_limits.clone(),
            dropped.clone(),
        ));
        Self {
            commands,
            status: current,
            stop,
            version,
            rate_limits,
            dropped,
            root,
        }
    }
}

#[async_trait]
impl SharedProviderRuntime for Host {
    fn is_closed(&self) -> bool {
        self.commands.is_closed()
    }

    async fn open_attachment(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime>, String> {
        let (frames, receive) = mpsc::channel(FRAME_COUNT);
        let (failed, failure) = watch::channel(None);
        let owner = launch.generation;
        let connection = Endpoint {
            commands: self.commands.clone(),
            frames: receive,
            failed: failure,
            owner,
            status: self.status.clone(),
            rate_limits: self.rate_limits.clone(),
            dropped: self.dropped.clone(),
        };
        let modes = launch.work_modes.clone().unwrap_or_else(default_modes);
        let policy = ModePolicy::for_id(&modes.runtime_mode)?;
        if let Some(grant) = &launch.agent_endpoint {
            grant.origin.bind(self.root);
        }
        events
            .send(ProviderEvent::VersionDetected {
                version: self.version.clone(),
            })
            .map_err(|_| "Engine is unavailable")?;
        connection
            .call(|reply| Command::Register {
                owner,
                reference: launch.conversation_reference.clone(),
                frames,
                failed,
                reply,
            })
            .await?;
        Ok(Box::new(AttachedRuntime::new(
            connection.into(),
            launch,
            policy,
        )))
    }

    async fn wait_for_exit(&self) {
        let _ = self
            .status
            .clone()
            .wait_for(|status| !matches!(status, Status::Running))
            .await;
    }

    async fn close(&self) -> Result<(), String> {
        self.stop.send_replace(true);
        wait_closed(self.status.clone()).await.map(|_| ())
    }
}

struct Route {
    thread: Option<String>,
    binding: bool,
    starting: bool,
    /// A compaction is starting: Codex answers `thread/compact/start` with
    /// nothing, and the Turn it starts is the first `turn/started` (GEN-73).
    compacting: bool,
    early_terminals: HashSet<String>,
    turn: Option<String>,
    frames: mpsc::Sender<Frame>,
    failed: watch::Sender<Option<String>>,
    space: Arc<Semaphore>,
    release: Option<Release>,
    terminals_need_cleanup: bool,
    unsubscribing: bool,
}

struct Release {
    reply: Reply<()>,
    deadline: Instant,
}

struct ServerRequest {
    owner: AttachmentId,
    method: String,
    submitted: bool,
    turn: Option<String>,
    /// A linked child thread's request: it lives while the parent's Turn does.
    child: bool,
}

enum ClientMethod {
    Attach,
    Turn,
    Compact,
    Unsubscribe,
    CleanTerminals,
    Other,
}

struct ClientRequest {
    owner: AttachmentId,
    method: ClientMethod,
    local_id: String,
    synchronous: bool,
    turn: Option<String>,
    expires: Instant,
}

#[derive(Default)]
struct Router {
    routes: HashMap<AttachmentId, Route>,
    threads: HashMap<String, AttachmentId>,
    /// Codex's own subagent threads, linked to the attachment whose Turn launched them
    /// (GEN-68). Released with that attachment.
    child_threads: HashMap<String, AttachmentId>,
    client: HashMap<String, ClientRequest>,
    server: HashMap<String, ServerRequest>,
    next_rpc: u64,
    rate_limits: RateLimits,
}

#[async_trait]
trait HostRuntime: Send {
    fn root_exited(&self) -> bool;
    /// Resolves when the root process exits.
    fn root_exit(&self) -> impl Future<Output = ()> + Send + 'static;
    fn transport_failed(&self) -> bool;
    async fn read_wire(&mut self) -> Result<(Value, usize), String>;
    async fn write(&mut self, message: &Value) -> Result<(), String>;
    async fn failure_detail(&mut self) -> Option<String>;
    async fn shutdown(&mut self) -> Result<(), String>;
}

#[async_trait]
impl HostRuntime for Runtime {
    fn root_exited(&self) -> bool {
        Runtime::root_exited(self)
    }

    fn root_exit(&self) -> impl Future<Output = ()> + Send + 'static {
        let exit = Runtime::root_exit(self);
        async move { exit.wait().await }
    }

    fn transport_failed(&self) -> bool {
        Runtime::transport_failed(self)
    }

    async fn read_wire(&mut self) -> Result<(Value, usize), String> {
        Runtime::read_wire(self).await
    }

    async fn write(&mut self, message: &Value) -> Result<(), String> {
        Runtime::write(self, message).await
    }

    async fn failure_detail(&mut self) -> Option<String> {
        Runtime::failure_detail(self).await
    }

    async fn shutdown(&mut self) -> Result<(), String> {
        Runtime::shutdown(self).await
    }
}

async fn serve(
    mut runtime: impl HostRuntime,
    mut commands: mpsc::Receiver<Command>,
    mut closing: watch::Receiver<bool>,
    status: watch::Sender<Status>,
    rate_limits: RateLimits,
    dropped: Arc<Notify>,
) {
    let mut router = Router {
        rate_limits,
        ..Router::default()
    };
    let exit = runtime.root_exit();
    tokio::pin!(exit);
    let mut exited = false;
    let result = loop {
        // One instant decides both, so no deadline can pass between them unseen.
        let now = Instant::now();
        if router.can_stop_for_release(now) {
            // All remaining routes are already closing. The owned
            // process can confirm cleanup without disrupting another
            // Session if native thread shutdown has stalled.
            break Ok(());
        }
        let deadline = router.next_deadline(now);
        let result = tokio::select! {
            biased;
            _ = async { let _ = closing.wait_for(|closing| *closing).await; } => break Ok(()),
            _ = &mut exit => {
                exited = true;
                Err("Codex runtime exited".into())
            }
            _ = async {
                match deadline {
                    Some(deadline) => sleep_until(deadline).await,
                    None => pending().await,
                }
            } => {
                router.expire_requests();
                Ok(())
            }
            _ = dropped.notified() => router.release_abandoned(&mut runtime).await,
            command = commands.recv() => match command {
                Some(command) => router.command(&mut runtime, command).await,
                None => break Ok(()),
            },
            frame = runtime.read_wire() => match frame {
                Ok((message, bytes)) => router.route_frame(&mut runtime, message, bytes).await,
                Err(error) => Err(error),
            }
        };
        if result.is_err() {
            break result;
        }
    };
    // Keep serving each attachment's final connection status until Job cleanup
    // confirms the process and all of its descendants are gone.
    commands.close();
    let lost = result.is_err();
    let (message, detail) = match result {
        Ok(()) => ("Codex runtime closed".into(), None),
        Err(error) if exited || runtime.transport_failed() || runtime.root_exited() => {
            // A provider can close stdin before the last stdout frame arrives.
            // Route validated terminal frames before failing later work.
            let message = tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    match runtime.read_wire().await {
                        Ok((frame, bytes)) => {
                            let _ = router.route_frame(&mut runtime, frame, bytes).await;
                        }
                        Err(error) => break error,
                    }
                }
            })
            .await
            .unwrap_or(error);
            (message, runtime.failure_detail().await)
        }
        Err(error) => (error, None),
    };
    status.send_replace(Status::Exited {
        message: message.clone(),
        detail: detail.clone(),
    });
    let cleanup = runtime.shutdown().await;
    drop(router);
    drop(commands);
    // Status::Exited supplies the reason to readers while cleanup runs.
    status.send_replace(Status::Closed {
        cleanup,
        message,
        detail,
        lost,
    });
}

impl Router {
    async fn command(
        &mut self,
        runtime: &mut impl HostRuntime,
        command: Command,
    ) -> Result<(), String> {
        match command {
            Command::Register {
                owner,
                reference,
                frames,
                failed,
                reply,
            } => {
                let occupied = reference
                    .as_ref()
                    .is_some_and(|thread| self.threads.contains_key(thread));
                if occupied || self.routes.contains_key(&owner) {
                    let _ = reply.send(Err(
                        "The Codex conversation already has an attachment".into()
                    ));
                    return Ok(());
                }
                if let Some(thread) = &reference {
                    self.threads.insert(thread.clone(), owner);
                    self.child_threads.remove(thread);
                }
                self.routes.insert(
                    owner,
                    Route {
                        thread: reference,
                        binding: false,
                        starting: false,
                        compacting: false,
                        early_terminals: HashSet::new(),
                        turn: None,
                        frames,
                        failed,
                        space: Arc::new(Semaphore::new(MAILBOX_BYTES)),
                        release: None,
                        unsubscribing: false,
                        terminals_need_cleanup: false,
                    },
                );
                if reply.send(Ok(())).is_err() {
                    self.finish_release(owner);
                }
            }
            Command::Write {
                owner,
                message,
                synchronous,
                permit,
                reply,
            } => {
                let result = self
                    .write(runtime, owner, message, synchronous, permit)
                    .await;
                let transport_lost = runtime.transport_failed();
                let error = result.as_ref().err().cloned();
                let _ = reply.send(result);
                if transport_lost {
                    return Err(error.unwrap_or_else(|| "Codex connection failed".into()));
                }
            }
            Command::Release {
                owner,
                has_tasks,
                reply,
            } => {
                if let Some(route) = self.routes.get_mut(&owner) {
                    route.terminals_need_cleanup = has_tasks;
                    route.release = Some(Release {
                        reply,
                        deadline: Instant::now() + RELEASE_DEADLINE,
                    });
                    self.begin_release(runtime, owner).await?;
                } else {
                    let _ = reply.send(Ok(()));
                }
            }
        }
        Ok(())
    }

    async fn write(
        &mut self,
        runtime: &mut impl HostRuntime,
        owner: AttachmentId,
        mut message: Value,
        synchronous: bool,
        permit: Option<WritePermit>,
    ) -> Result<Option<String>, String> {
        let route = self
            .routes
            .get_mut(&owner)
            .filter(|route| route.release.is_none() && route.failed.borrow().is_none())
            .ok_or("The Codex attachment closed")?;
        if message.get("method").is_none() {
            let key = request_key(&message["id"]).ok_or("Invalid Codex request id")?;
            let Some(request) = self.server.get_mut(&key).filter(|request| {
                request.owner == owner
                    && !request.submitted
                    && request
                        .turn
                        .as_ref()
                        .is_none_or(|turn| route.turn.as_ref() == Some(turn))
            }) else {
                return Ok(None);
            };
            if let Some(permit) = permit
                && !permit.claim()?
            {
                return Ok(None);
            }
            request.submitted = true;
            runtime.write(&message).await?;
            return Ok(Some(key));
        }

        let method = message["method"].as_str().ok_or("Invalid Codex method")?;
        if !message["id"].is_string() {
            return Err("Missing Codex RPC id".into());
        }
        let params = &message["params"];
        let attaching = matches!(method, "thread/start" | "thread/fork")
            || (method == "thread/resume" && params.get("cwd").is_some());
        let thread = params["threadId"].as_str();
        // Stop of the parent also interrupts its linked children's Turns.
        let child_interrupt = method == "turn/interrupt"
            && thread.is_some_and(|thread| self.child_threads.get(thread) == Some(&owner));
        if !(method == "config/read" && thread.is_none())
            && (!attaching || method == "thread/resume")
            && thread != route.thread.as_deref()
            && !child_interrupt
        {
            return Err("Codex RPC belongs to another attachment".into());
        }
        let turn = params["turnId"]
            .as_str()
            .or_else(|| params["expectedTurnId"].as_str())
            .map(str::to_owned);
        if !child_interrupt
            && turn
                .as_ref()
                .is_some_and(|turn| route.turn.as_ref() != Some(turn))
        {
            return Ok(None);
        }
        let starts_turn = matches!(method, "turn/start" | "thread/compact/start");
        if starts_turn && (route.starting || route.turn.is_some()) {
            return Err("Codex already has a live Turn on this attachment".into());
        }
        if let Some(permit) = permit
            && !permit.claim()?
        {
            return Ok(None);
        }
        let method = if attaching {
            route.binding = true;
            ClientMethod::Attach
        } else if method == "turn/start" {
            route.starting = true;
            ClientMethod::Turn
        } else if starts_turn {
            route.starting = true;
            route.compacting = true;
            ClientMethod::Compact
        } else {
            ClientMethod::Other
        };
        let result = self
            .send_rpc(runtime, owner, &mut message, method, synchronous, turn)
            .await;
        if result.is_err()
            && let Some(route) = self.routes.get_mut(&owner)
        {
            if attaching {
                route.binding = false;
            }
            if matches!(
                message["method"].as_str(),
                Some("turn/start" | "thread/compact/start")
            ) {
                route.starting = false;
                route.compacting = false;
            }
        }
        result.map(Some)
    }

    async fn send_rpc(
        &mut self,
        runtime: &mut impl HostRuntime,
        owner: AttachmentId,
        message: &mut Value,
        method: ClientMethod,
        synchronous: bool,
        turn: Option<String>,
    ) -> Result<String, String> {
        let local_id = message["id"].as_str().expect("client RPC id").to_owned();
        self.next_rpc = self
            .next_rpc
            .checked_add(1)
            .expect("Codex RPC ids exhausted");
        let id = format!("{local_id}@{}", self.next_rpc);
        message["id"] = json!(id);
        runtime.write(message).await?;
        self.client.insert(
            id.clone(),
            ClientRequest {
                owner,
                method,
                local_id,
                synchronous,
                turn,
                expires: Instant::now() + RPC_EXPIRY,
            },
        );
        Ok(id)
    }

    async fn route_frame(
        &mut self,
        runtime: &mut impl HostRuntime,
        mut message: Value,
        bytes: usize,
    ) -> Result<(), String> {
        let Some(method) = message["method"].as_str() else {
            let Some(pending) = message["id"].as_str().and_then(|id| self.client.remove(id)) else {
                return Ok(());
            };
            return self.client_response(runtime, message, bytes, pending).await;
        };
        let params = &message["params"];
        let thread = params["threadId"].as_str();
        let attached = thread.and_then(|thread| self.threads.get(thread)).copied();
        // A thread attached as a conversation is never also another attachment's child.
        let child_owner = thread
            .filter(|_| attached.is_none())
            .and_then(|thread| self.child_threads.get(thread))
            .copied();
        let owner = attached.or(child_owner);
        if let Some(owner) = owner
            && matches!(method, "item/started" | "item/completed")
        {
            for child in linked_children(&params["item"]) {
                if !self.threads.contains_key(&child) && !self.child_threads.contains_key(&child) {
                    self.child_threads.insert(child, owner);
                }
            }
        }
        if method == "thread/closed" && child_owner.is_some() {
            // A child thread closing ends only its link; the parent's conversation lives on.
            if let Some(thread) = thread {
                self.child_threads.remove(thread);
            }
            return Ok(());
        }
        if method == "thread/closed" {
            if let Some(owner) = owner {
                let route = &self.routes[&owner];
                if route.release.is_none() {
                    route
                        .failed
                        .send_replace(Some("Codex unloaded the conversation".into()));
                }
                self.finish_release(owner);
            }
            return Ok(());
        }
        if method == crate::usage_limits::UPDATED_METHOD && message.get("id").is_none() {
            // Every attachment reads the host's snapshot for a limit's reset,
            // also between Turns; one live consumer publishes the update.
            crate::usage_limits::record_snapshot(&self.rate_limits, params);
            if let Some(owner) = self
                .routes
                .iter()
                .find_map(|(owner, route)| route.turn.is_some().then_some(*owner))
            {
                self.deliver(owner, message, bytes);
            }
            return Ok(());
        }
        if method == "serverRequest/resolved" {
            let Some(owner) = owner else { return Ok(()) };
            let Some(key) = request_key(&params["requestId"]) else {
                return Ok(());
            };
            if self
                .server
                .get(&key)
                .is_none_or(|request| request.owner != owner)
            {
                return Ok(());
            }
            self.server.remove(&key);
            self.deliver(owner, message, bytes);
            return Ok(());
        }
        if let Some(id) = message.get("id") {
            let key = request_key(id);
            if key
                .as_ref()
                .is_some_and(|key| self.server.contains_key(key))
            {
                // A wire id is global on this connection. Keep its original
                // owner and never answer a second request with that id.
                return Ok(());
            }
            let Some(owner) = owner.filter(|owner| {
                let route = &self.routes[owner];
                route.release.is_none()
                    && route.failed.borrow().is_none()
                    && (route.starting || route.turn.is_some())
            }) else {
                return if key.is_some() {
                    decline(runtime, id, method).await
                } else {
                    Ok(())
                };
            };
            // A child's request names the child's own Turn; it lives while the parent's does.
            let turn = params["turnId"]
                .as_str()
                .filter(|_| child_owner.is_none())
                .map(str::to_owned);
            if child_owner.is_none()
                && let Some(active) = &self.routes[&owner].turn
                && turn.as_ref() != Some(active)
            {
                return if key.is_some() {
                    decline(runtime, id, method).await
                } else {
                    Ok(())
                };
            }
            let Some(key) = key else {
                // The addressed Turn reports its malformed request without
                // submitting a response on an unusable JSON-RPC id.
                self.deliver(owner, message, bytes);
                return Ok(());
            };
            if self
                .server
                .values()
                .filter(|request| request.owner == owner)
                .count()
                >= MAX_REQUESTS
            {
                self.fail_route(owner, "Codex sent too many pending requests");
                return decline(runtime, id, method).await;
            }
            self.server.insert(
                key,
                ServerRequest {
                    owner,
                    method: method.into(),
                    submitted: false,
                    turn,
                    child: child_owner.is_some(),
                },
            );
            self.deliver(owner, message, bytes);
            return Ok(());
        }
        if let Some(owner) = owner {
            if method == "turn/started"
                && child_owner.is_none()
                && let Some(turn) = params["turn"]["id"].as_str()
                && let Some(route) = self.routes.get_mut(&owner)
                && route.compacting
            {
                route.compacting = false;
                route.starting = false;
                route.turn = Some(turn.into());
            }
            if method == "turn/completed"
                && child_owner.is_none()
                && let Some(turn) = params["turn"]["id"].as_str()
            {
                let route = self.routes.get_mut(&owner).expect("frame owner");
                if route.turn.as_deref() == Some(turn) {
                    route.turn = None;
                    // A child's request outlives the parent's Turn at Codex; with no Turn left to
                    // answer it, it is declined rather than left waiting (GEN-68).
                    let children = self.take_requests_to_decline(owner, |request| request.child);
                    for (id, method) in children {
                        decline(runtime, &id, &method).await?;
                    }
                    self.server.retain(|_, request| request.owner != owner);
                    // Children report only while their parent's Turn runs.
                    self.child_threads
                        .retain(|_, child_owner| *child_owner != owner);
                } else if route.starting && route.early_terminals.len() < MAX_REQUESTS {
                    route.early_terminals.insert(turn.into());
                }
            }
            self.deliver(owner, message.take(), bytes);
        }
        Ok(())
    }

    async fn client_response(
        &mut self,
        runtime: &mut impl HostRuntime,
        mut message: Value,
        bytes: usize,
        pending: ClientRequest,
    ) -> Result<(), String> {
        let owner = pending.owner;
        let Some(route) = self.routes.get_mut(&owner) else {
            return Ok(());
        };
        match pending.method {
            ClientMethod::Attach => {
                route.binding = false;
                if let Some(thread) = message["result"]["thread"]["id"].as_str() {
                    if self
                        .threads
                        .get(thread)
                        .is_some_and(|current| *current != owner)
                    {
                        message
                            .as_object_mut()
                            .expect("RPC response")
                            .remove("result");
                        message["error"] = json!({"code":-32600,"message":"Codex returned an already attached conversation"});
                    } else if route.thread.as_deref().is_none_or(|known| known == thread) {
                        route.thread = Some(thread.into());
                        self.threads.insert(thread.into(), owner);
                        self.child_threads.remove(thread);
                    }
                }
            }
            ClientMethod::Turn => {
                route.starting = false;
                let ended = std::mem::take(&mut route.early_terminals);
                if message["result"]["turn"]["status"] == "inProgress" {
                    route.turn = message["result"]["turn"]["id"]
                        .as_str()
                        .filter(|turn| !ended.contains(*turn))
                        .map(str::to_owned);
                }
                let live_turn = route.turn.clone();
                let rejected = self.take_requests_to_decline(owner, |request| {
                    live_turn.is_none() || (!request.child && live_turn != request.turn)
                });
                for (id, method) in rejected {
                    decline(runtime, &id, &method).await?;
                }
                // A Turn that ended before this reply leaves its children unlinked, as
                // `turn/completed` does for one that ends later.
                if live_turn.is_none() {
                    self.child_threads
                        .retain(|_, child_owner| *child_owner != owner);
                }
            }
            // The compaction's Turn arrives as `turn/started`; a refusal starts none.
            ClientMethod::Compact => {
                if message.get("result").is_none() {
                    route.starting = false;
                    route.compacting = false;
                }
            }
            ClientMethod::CleanTerminals => {
                if let Some(route) = self.routes.get_mut(&owner)
                    && message.get("error").is_none()
                    && message.get("result").is_some()
                {
                    route.terminals_need_cleanup = false;
                }
                return Ok(());
            }
            ClientMethod::Unsubscribe => {
                if message["result"]["status"] == "notLoaded" {
                    self.finish_release(owner);
                }
                return Ok(());
            }
            ClientMethod::Other => {
                if pending
                    .turn
                    .as_deref()
                    .is_some_and(|turn| route.turn.as_deref() != Some(turn))
                {
                    return Ok(());
                }
            }
        }
        if self.routes[&owner].release.is_some() {
            self.begin_release(runtime, owner).await?;
        } else {
            if !pending.synchronous {
                message["id"] = json!(pending.local_id);
            }
            self.deliver(owner, message, bytes);
        }
        Ok(())
    }

    fn fail_route(&self, owner: AttachmentId, reason: &str) {
        if let Some(route) = self.routes.get(&owner) {
            route.failed.send_replace(Some(reason.into()));
        }
    }

    fn deliver(&self, owner: AttachmentId, message: Value, bytes: usize) {
        let Some(route) = self
            .routes
            .get(&owner)
            .filter(|route| route.release.is_none() && route.failed.borrow().is_none())
        else {
            return;
        };
        let Ok(space) = route.space.clone().try_acquire_many_owned(bytes as u32) else {
            self.fail_route(owner, "Codex exceeded the attachment output backlog");
            return;
        };
        if route
            .frames
            .try_send(Frame {
                message,
                bytes,
                _space: space,
            })
            .is_err()
        {
            self.fail_route(owner, "Codex exceeded the attachment frame backlog");
        }
    }

    async fn begin_release(
        &mut self,
        runtime: &mut impl HostRuntime,
        owner: AttachmentId,
    ) -> Result<(), String> {
        let route = self.routes.get_mut(&owner).expect("release owner");
        if route.binding || route.starting || route.unsubscribing {
            return Ok(());
        }
        let Some(thread) = route.thread.clone() else {
            self.finish_release(owner);
            return Ok(());
        };
        route.unsubscribing = true;
        let terminals_need_cleanup = route.terminals_need_cleanup;
        let turn = route.turn.clone();
        let requests = self.take_requests_to_decline(owner, |_| true);
        for (id, method) in requests {
            decline(runtime, &id, &method).await?;
        }
        if let Some(turn) = turn {
            self.send_rpc(
                runtime,
                owner,
                &mut json!({"id":"bytebite-code:release-interrupt","method":"turn/interrupt",
                "params":{"threadId":thread,"turnId":turn}}),
                ClientMethod::Other,
                false,
                None,
            )
            .await?;
        }
        if terminals_need_cleanup {
            self.send_rpc(runtime, owner, &mut json!({"id":"bytebite-code:release-terminals","method":"thread/backgroundTerminals/clean",
                "params":{"threadId":thread}}), ClientMethod::CleanTerminals, false, None).await?;
        }
        self.send_rpc(
            runtime,
            owner,
            &mut json!({"id":"bytebite-code:unsubscribe","method":"thread/unsubscribe",
            "params":{"threadId":thread}}),
            ClientMethod::Unsubscribe,
            false,
            None,
        )
        .await?;
        Ok(())
    }

    fn take_requests_to_decline(
        &mut self,
        owner: AttachmentId,
        retire: impl Fn(&ServerRequest) -> bool,
    ) -> Vec<(Value, String)> {
        let mut pending = Vec::new();
        self.server.retain(|id, request| {
            if request.owner != owner || !retire(request) {
                return true;
            }
            if !request.submitted {
                pending.push((
                    serde_json::from_str(id).expect("encoded request id"),
                    request.method.clone(),
                ));
            }
            false
        });
        pending
    }

    fn finish_release(&mut self, owner: AttachmentId) {
        if let Some(route) = self.routes.remove(&owner) {
            if let Some(thread) = route.thread {
                self.threads.remove(&thread);
            }
            self.child_threads
                .retain(|_, child_owner| *child_owner != owner);
            self.client.retain(|_, pending| pending.owner != owner);
            self.server.retain(|_, request| request.owner != owner);
            if let Some(release) = route.release {
                // Unloading the thread does not confirm that its terminals stopped.
                // The endpoint reports RuntimeLost while the shared host stays usable.
                if route.terminals_need_cleanup {
                    route.failed.send_replace(Some(
                        "Codex did not confirm background terminal cleanup".into(),
                    ));
                }
                let _ = release.reply.send(Ok(()));
            }
        }
    }

    /// A timed-out attach or start may still create work. Its eventual
    /// response is needed for targeted release, even if its waiter left.
    fn expires(pending: &ClientRequest) -> bool {
        !matches!(pending.method, ClientMethod::Attach | ClientMethod::Turn)
    }

    fn expire_requests(&mut self) {
        let now = Instant::now();
        self.client
            .retain(|_, pending| !Self::expires(pending) || pending.expires > now);
    }

    async fn release_abandoned(&mut self, runtime: &mut impl HostRuntime) -> Result<(), String> {
        let abandoned: Vec<_> = self
            .routes
            .iter()
            .filter_map(|(owner, route)| {
                (route.frames.is_closed() && route.release.is_none()).then_some(*owner)
            })
            .collect();
        for owner in abandoned {
            let (reply, _) = oneshot::channel();
            self.routes
                .get_mut(&owner)
                .expect("abandoned route")
                .release = Some(Release {
                reply,
                deadline: Instant::now() + RELEASE_DEADLINE,
            });
            self.begin_release(runtime, owner).await?;
        }
        Ok(())
    }

    /// When something falls due with no command or frame: a request's expiry,
    /// or the release deadline that may end the host. A deadline that passed
    /// while another route was live waits for that route to change.
    fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let requests = self
            .client
            .values()
            .filter(|pending| Self::expires(pending))
            .map(|pending| pending.expires);
        let releases = self
            .routes
            .values()
            .filter_map(|route| route.release.as_ref())
            .map(|release| release.deadline)
            .filter(|deadline| *deadline > now);
        requests.chain(releases).min()
    }

    fn can_stop_for_release(&self, now: Instant) -> bool {
        !self.routes.is_empty()
            && self.routes.values().all(|route| {
                route
                    .release
                    .as_ref()
                    .is_some_and(|release| release.deadline <= now)
            })
    }
}

fn request_key(id: &Value) -> Option<String> {
    (id.is_string() || id.as_i64().is_some()).then(|| id.to_string())
}

async fn decline(runtime: &mut impl HostRuntime, id: &Value, method: &str) -> Result<(), String> {
    let response = if method == mcp_approval::METHOD {
        json!({"id":id,"result":{"action":"decline"}})
    } else {
        json!({"id":id,"error":{"code":-32600,"message":"No matching live Codex Turn for this request"}})
    };
    runtime.write(&response).await
}

/// The child threads a collaboration Item links: a `subAgentActivity`'s thread or a
/// `spawnAgent` call's receivers.
fn linked_children(item: &Value) -> Vec<String> {
    match item["type"].as_str() {
        Some("subAgentActivity") => item["agentThreadId"]
            .as_str()
            .map(|thread| vec![thread.to_owned()])
            .unwrap_or_default(),
        Some("collabAgentToolCall") if item["tool"] == "spawnAgent" => item["receiverThreadIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|thread| thread.as_str().map(str::to_owned))
            .collect(),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeRuntime {
        frames: mpsc::Receiver<Result<(Value, usize), String>>,
        writes: mpsc::UnboundedSender<Value>,
        exited: watch::Receiver<bool>,
        /// How often the host went back to waiting.
        waits: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl HostRuntime for FakeRuntime {
        fn root_exited(&self) -> bool {
            *self.exited.borrow()
        }

        fn root_exit(&self) -> impl Future<Output = ()> + Send + 'static {
            let mut exited = self.exited.clone();
            async move {
                if exited.wait_for(|exited| *exited).await.is_err() {
                    pending().await
                }
            }
        }

        fn transport_failed(&self) -> bool {
            false
        }

        async fn read_wire(&mut self) -> Result<(Value, usize), String> {
            self.waits.fetch_add(1, Ordering::Relaxed);
            self.frames
                .recv()
                .await
                .unwrap_or_else(|| Err("Codex runtime exited".into()))
        }

        async fn write(&mut self, message: &Value) -> Result<(), String> {
            let _ = self.writes.send(message.clone());
            Ok(())
        }

        async fn failure_detail(&mut self) -> Option<String> {
            None
        }

        async fn shutdown(&mut self) -> Result<(), String> {
            Ok(())
        }
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    struct Fixture {
        frames: mpsc::Sender<Result<(Value, usize), String>>,
        writes: mpsc::UnboundedReceiver<Value>,
        commands: mpsc::Sender<Command>,
        status: watch::Receiver<Status>,
        exited: watch::Sender<bool>,
        dropped: Arc<Notify>,
        waits: Arc<AtomicUsize>,
        _stop: watch::Sender<bool>,
    }

    impl Fixture {
        fn serve() -> Self {
            let (frames, frames_rx) = mpsc::channel(16);
            let (writes_tx, writes) = mpsc::unbounded_channel();
            let (commands, commands_rx) = mpsc::channel(16);
            let (_stop, closing) = watch::channel(false);
            let (status_tx, status) = watch::channel(Status::Running);
            let (exited, exited_rx) = watch::channel(false);
            let dropped = Arc::new(Notify::new());
            let waits = Arc::new(AtomicUsize::new(0));
            tokio::spawn(serve(
                FakeRuntime {
                    frames: frames_rx,
                    writes: writes_tx,
                    exited: exited_rx,
                    waits: waits.clone(),
                },
                commands_rx,
                closing,
                status_tx,
                RateLimits::default(),
                dropped.clone(),
            ));
            Self {
                frames,
                writes,
                commands,
                status,
                exited,
                dropped,
                waits,
                _stop,
            }
        }

        async fn attach(&self, reference: Option<&str>) -> Endpoint {
            let (frames, receive) = mpsc::channel(16);
            let (failed, failure) = watch::channel(None);
            let owner = RuntimeGeneration::next();
            let endpoint = Endpoint {
                owner,
                commands: self.commands.clone(),
                frames: receive,
                failed: failure,
                status: self.status.clone(),
                rate_limits: RateLimits::default(),
                dropped: self.dropped.clone(),
            };
            endpoint
                .call(|reply| Command::Register {
                    owner,
                    reference: reference.map(str::to_owned),
                    frames,
                    failed,
                    reply,
                })
                .await
                .unwrap();
            endpoint
        }

        async fn send(&self, message: Value) {
            self.frames.send(Ok((message, 64))).await.unwrap();
            settle().await;
        }

        fn written(&mut self) -> Vec<Value> {
            std::iter::from_fn(|| self.writes.try_recv().ok()).collect()
        }

        /// How often the host woke while `seconds` passed.
        async fn wakes(&self, seconds: u64) -> usize {
            settle().await;
            let before = self.waits.load(Ordering::Relaxed);
            for _ in 0..seconds * 10 {
                tokio::time::advance(Duration::from_millis(100)).await;
                settle().await;
            }
            self.waits.load(Ordering::Relaxed) - before
        }
    }

    /// A long silent Turn, and an attach Codex never answers, which is kept
    /// for its late reply, leave nothing to wake for. The process ending is
    /// still seen at once.
    #[tokio::test(start_paused = true)]
    async fn a_silent_turn_and_an_unanswered_attach_wake_nothing() {
        let mut host = Fixture::serve();
        let working = host.attach(Some("thread-1")).await;
        let start = working
            .write(
                json!({"id":"start","method":"turn/start","params":{"threadId":"thread-1"}}),
                true,
                None,
            )
            .await
            .unwrap()
            .unwrap();
        host.send(json!({"id":start,"result":{"turn":{"id":"turn-1","status":"inProgress"}}}))
            .await;
        let unanswered = host.attach(None).await;
        unanswered
            .write(
                json!({"id":"new","method":"thread/start","params":{}}),
                true,
                None,
            )
            .await
            .unwrap();
        assert_eq!(host.wakes(60).await, 0);
        // Only a request that expires wakes the host, once.
        working
            .write(
                json!({"id":"read","method":"thread/read","params":{"threadId":"thread-1"}}),
                true,
                None,
            )
            .await
            .unwrap();
        assert_eq!(host.wakes(60).await, 1);

        host.exited.send_replace(true);
        drop(host.frames);
        host.frames = mpsc::channel(1).0;
        settle().await;
        assert!(matches!(
            *host.status.borrow(),
            Status::Closed { lost: true, .. }
        ));
    }

    /// A stalled release may end the host only once every other attachment is
    /// gone too: at its own deadline, or whenever the last live one leaves
    /// after it. Until then its passed deadline wakes nothing.
    #[tokio::test(start_paused = true)]
    async fn a_stalled_release_ends_the_host_once_no_live_attachment_is_left() {
        let host = Fixture::serve();
        let stalled = host.attach(Some("stalled")).await;
        let live = host.attach(Some("live")).await;
        let stalled = tokio::spawn(stalled.release(false));
        assert!(host.wakes(60).await <= 2, "the deadline and the RPC expiry");
        assert_eq!(host.wakes(60).await, 0);
        assert!(matches!(*host.status.borrow(), Status::Running));

        let live = tokio::spawn(live.release(false));
        settle().await;
        host.send(json!({"method":"thread/closed","params":{"threadId":"live"}}))
            .await;
        assert!(matches!(
            *host.status.borrow(),
            Status::Closed { lost: false, .. }
        ));
        assert!(live.await.unwrap().is_ok());
        assert!(stalled.await.unwrap().is_ok());

        // Alone, the deadline itself ends the host.
        let host = Fixture::serve();
        let alone = host.attach(Some("alone")).await;
        let alone = tokio::spawn(alone.release(false));
        host.wakes(14).await;
        assert!(matches!(*host.status.borrow(), Status::Running));
        host.wakes(2).await;
        assert!(matches!(
            *host.status.borrow(),
            Status::Closed { lost: false, .. }
        ));
        assert!(alone.await.unwrap().is_ok());
    }

    /// An attachment dropped without a release, as an aborted task leaves it,
    /// is unsubscribed at once.
    #[tokio::test(start_paused = true)]
    async fn a_dropped_attachment_is_released_without_a_timer() {
        let mut host = Fixture::serve();
        let endpoint = host.attach(Some("thread-1")).await;
        drop(endpoint);
        settle().await;
        let written = host.written();
        assert!(
            written
                .iter()
                .any(|message| message["method"] == "thread/unsubscribe"
                    && message["params"]["threadId"] == "thread-1"),
            "{written:?}"
        );
    }

    // GEN-72: an account-wide usage update that arrives while no attachment has a
    // Turn still gives every attachment the reset of an exhausted window.
    #[tokio::test(start_paused = true)]
    async fn a_usage_update_without_a_turn_refreshes_the_shared_limit() {
        let (frames_tx, frames_rx) = mpsc::channel(16);
        let (writes_tx, _writes_rx) = mpsc::unbounded_channel();
        let (_commands_tx, commands_rx) = mpsc::channel(16);
        let (_stop_tx, closing_rx) = watch::channel(false);
        let (status_tx, _status_rx) = watch::channel(Status::Running);
        let rate_limits = RateLimits::default();
        let _task = tokio::spawn(serve(
            FakeRuntime {
                frames: frames_rx,
                writes: writes_tx,
                exited: watch::channel(false).1,
                waits: Arc::default(),
            },
            commands_rx,
            closing_rx,
            status_tx,
            rate_limits.clone(),
            Arc::default(),
        ));
        let update = json!({"method": crate::usage_limits::UPDATED_METHOD, "params": {"rateLimits": {
            "limitId": "codex",
            "primary": {"usedPercent": 100, "windowDurationMins": 300, "resetsAt": 1_800_000_000}
        }}});
        frames_tx.send(Ok((update, 64))).await.unwrap();
        settle().await;
        let known = rate_limits.lock().unwrap().clone();
        assert_eq!(
            crate::usage_limits::exhausted_reset(&known),
            Some(1_800_000_000_000.0)
        );
    }

    // GEN-68: a linked child's request still open when the parent's Turn completes is
    // declined at Codex, and the child thread closing ends only its link, never the parent.
    #[tokio::test(start_paused = true)]
    async fn a_childs_open_request_is_declined_at_turn_end_and_its_close_spares_the_parent() {
        let (frames_tx, frames_rx) = mpsc::channel(16);
        let (writes_tx, mut writes_rx) = mpsc::unbounded_channel();
        let (commands_tx, commands_rx) = mpsc::channel(16);
        let (_stop_tx, closing_rx) = watch::channel(false);
        let (status_tx, _status_rx) = watch::channel(Status::Running);
        let _task = tokio::spawn(serve(
            FakeRuntime {
                frames: frames_rx,
                writes: writes_tx,
                exited: watch::channel(false).1,
                waits: Arc::default(),
            },
            commands_rx,
            closing_rx,
            status_tx,
            RateLimits::default(),
            Arc::default(),
        ));
        let owner = RuntimeGeneration::next();
        let (route_frames_tx, mut route_frames_rx) = mpsc::channel(16);
        let (failed_tx, failed_rx) = watch::channel(None);
        let (reply_tx, reply_rx) = oneshot::channel();
        commands_tx
            .send(Command::Register {
                owner,
                reference: Some("thread-a".into()),
                frames: route_frames_tx,
                failed: failed_tx,
                reply: reply_tx,
            })
            .await
            .unwrap();
        reply_rx.await.unwrap().unwrap();
        let (reply_tx, _reply_rx) = oneshot::channel();
        commands_tx
            .send(Command::Write {
                owner,
                message: json!({"id":"start","method":"turn/start","params":{"threadId":"thread-a"}}),
                synchronous: false,
                permit: None,
                reply: reply_tx,
            })
            .await
            .unwrap();
        settle().await;
        let start = writes_rx.recv().await.unwrap();
        let frame = |value: Value| Ok((value, 64));
        frames_tx
            .send(frame(
                json!({"id":start["id"],"result":{"turn":{"id":"turn-a","status":"inProgress"}}}),
            ))
            .await
            .unwrap();
        frames_tx
            .send(frame(json!({"method":"item/started","params":{"threadId":"thread-a","turnId":"turn-a",
                "item":{"id":"spawn","type":"collabAgentToolCall","tool":"spawnAgent","receiverThreadIds":["child-a"]}}})))
            .await
            .unwrap();
        frames_tx
            .send(frame(json!({"id":"child-request","method":"item/commandExecution/requestApproval",
                "params":{"threadId":"child-a","turnId":"turn-child","itemId":"cmd","command":"cargo test"}})))
            .await
            .unwrap();
        settle().await;
        let mut delivered = vec![];
        while let Ok(frame) = route_frames_rx.try_recv() {
            delivered.push(frame.message);
        }
        assert!(
            delivered
                .iter()
                .any(|message| message["id"] == "child-request"),
            "the child's request reaches its parent's attachment: {delivered:?}"
        );
        frames_tx
            .send(frame(
                json!({"method":"thread/closed","params":{"threadId":"child-a"}}),
            ))
            .await
            .unwrap();
        frames_tx
            .send(frame(
                json!({"method":"turn/completed","params":{"threadId":"thread-a",
                "turn":{"id":"turn-a","status":"completed"}}}),
            ))
            .await
            .unwrap();
        settle().await;
        let mut declined = vec![];
        while let Ok(write) = writes_rx.try_recv() {
            declined.push(write);
        }
        assert!(
            declined
                .iter()
                .any(|write| write["id"] == "child-request" && write.get("error").is_some()),
            "{declined:?}"
        );
        assert!(
            failed_rx.borrow().is_none(),
            "the parent's attachment lives on"
        );
    }

    // GEN-73: Codex answers a compaction's start with nothing; the Turn it starts, named by
    // `turn/started`, is the attachment's live Turn until it completes, so its Stop reaches
    // Codex and the next prompt can start.
    #[tokio::test(start_paused = true)]
    async fn a_compaction_adopts_the_turn_codex_starts_for_it() {
        let (frames_tx, frames_rx) = mpsc::channel(16);
        let (writes_tx, mut writes_rx) = mpsc::unbounded_channel();
        let (commands_tx, commands_rx) = mpsc::channel(16);
        let (_stop_tx, closing_rx) = watch::channel(false);
        let (status_tx, _status_rx) = watch::channel(Status::Running);
        let _task = tokio::spawn(serve(
            FakeRuntime {
                frames: frames_rx,
                writes: writes_tx,
                exited: watch::channel(false).1,
                waits: Arc::default(),
            },
            commands_rx,
            closing_rx,
            status_tx,
            RateLimits::default(),
            Arc::default(),
        ));
        let owner = RuntimeGeneration::next();
        let (route_frames_tx, _route_frames_rx) = mpsc::channel(16);
        let (failed_tx, failed_rx) = watch::channel(None);
        let (reply_tx, reply_rx) = oneshot::channel();
        commands_tx
            .send(Command::Register {
                owner,
                reference: Some("thread-a".into()),
                frames: route_frames_tx,
                failed: failed_tx,
                reply: reply_tx,
            })
            .await
            .unwrap();
        reply_rx.await.unwrap().unwrap();
        let write = |message: Value| {
            let commands = commands_tx.clone();
            async move {
                let (reply, written) = oneshot::channel();
                commands
                    .send(Command::Write {
                        owner,
                        message,
                        synchronous: false,
                        permit: None,
                        reply,
                    })
                    .await
                    .unwrap();
                settle().await;
                written.await.unwrap()
            }
        };
        let frame = |value: Value| Ok((value, 64));
        let (reply, _written) = oneshot::channel();
        commands_tx
            .send(Command::Write {
                owner,
                message: json!({"id":"compact","method":"thread/compact/start","params":{"threadId":"thread-a"}}),
                synchronous: false,
                permit: None,
                reply,
            })
            .await
            .unwrap();
        settle().await;
        let start = writes_rx.recv().await.unwrap();
        frames_tx
            .send(frame(json!({"id":start["id"],"result":{}})))
            .await
            .unwrap();
        frames_tx
            .send(frame(
                json!({"method":"turn/started","params":{"threadId":"thread-a",
                "turn":{"id":"turn-c","status":"inProgress","items":[]}}}),
            ))
            .await
            .unwrap();
        settle().await;
        assert!(
            write(json!({"id":"again","method":"turn/start","params":{"threadId":"thread-a"}}))
                .await
                .is_err(),
            "no second Turn starts while the compaction runs"
        );
        assert!(
            write(json!({"id":"stop","method":"turn/interrupt",
                "params":{"threadId":"thread-a","turnId":"turn-c"}}))
            .await
            .unwrap()
            .is_some(),
            "Stop reaches the compaction's Turn"
        );
        frames_tx
            .send(frame(
                json!({"method":"turn/completed","params":{"threadId":"thread-a",
                "turn":{"id":"turn-c","status":"completed","items":[]}}}),
            ))
            .await
            .unwrap();
        settle().await;
        assert!(
            write(json!({"id":"next","method":"turn/start","params":{"threadId":"thread-a"}}))
                .await
                .unwrap()
                .is_some(),
            "the next prompt starts once the compaction completed"
        );
        assert!(failed_rx.borrow().is_none());
    }

    // Gemini round 2, partial #2: a Turn that ends before Codex answers its start leaves no
    // child linked to the attachment, as a Turn that ends later does.
    #[tokio::test(start_paused = true)]
    async fn a_turn_that_ends_before_its_start_reply_unlinks_its_children() {
        let (frames_tx, frames_rx) = mpsc::channel(16);
        let (writes_tx, mut writes_rx) = mpsc::unbounded_channel();
        let (commands_tx, commands_rx) = mpsc::channel(16);
        let (_stop_tx, closing_rx) = watch::channel(false);
        let (status_tx, _status_rx) = watch::channel(Status::Running);
        let _task = tokio::spawn(serve(
            FakeRuntime {
                frames: frames_rx,
                writes: writes_tx,
                exited: watch::channel(false).1,
                waits: Arc::default(),
            },
            commands_rx,
            closing_rx,
            status_tx,
            RateLimits::default(),
            Arc::default(),
        ));
        let owner = RuntimeGeneration::next();
        let (route_frames_tx, mut route_frames_rx) = mpsc::channel(16);
        let (failed_tx, _failed_rx) = watch::channel(None);
        let (reply_tx, reply_rx) = oneshot::channel();
        commands_tx
            .send(Command::Register {
                owner,
                reference: Some("thread-a".into()),
                frames: route_frames_tx,
                failed: failed_tx,
                reply: reply_tx,
            })
            .await
            .unwrap();
        reply_rx.await.unwrap().unwrap();
        let (reply_tx, _reply_rx) = oneshot::channel();
        commands_tx
            .send(Command::Write {
                owner,
                message: json!({"id":"start","method":"turn/start","params":{"threadId":"thread-a"}}),
                synchronous: false,
                permit: None,
                reply: reply_tx,
            })
            .await
            .unwrap();
        settle().await;
        let start = writes_rx.recv().await.unwrap();
        let frame = |value: Value| Ok((value, 64));
        for message in [
            json!({"method":"item/started","params":{"threadId":"thread-a","turnId":"turn-a",
                "item":{"id":"spawn","type":"collabAgentToolCall","tool":"spawnAgent","receiverThreadIds":["child-a"]}}}),
            json!({"method":"turn/completed","params":{"threadId":"thread-a",
                "turn":{"id":"turn-a","status":"completed"}}}),
            json!({"id":start["id"],"result":{"turn":{"id":"turn-a","status":"inProgress"}}}),
            json!({"method":"item/started","params":{"threadId":"child-a","turnId":"turn-child",
                "item":{"id":"late","type":"agentMessage","text":""}}}),
        ] {
            frames_tx.send(frame(message)).await.unwrap();
        }
        settle().await;
        let mut delivered = vec![];
        while let Ok(frame) = route_frames_rx.try_recv() {
            delivered.push(frame.message);
        }
        assert!(
            !delivered
                .iter()
                .any(|message| message["params"]["threadId"] == "child-a"),
            "the ended Turn's child no longer reports to the attachment: {delivered:?}"
        );
    }
}
