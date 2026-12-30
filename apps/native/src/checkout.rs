//! Local checkout picker. Draft choices have no Git side effects until the
//! desktop hands the original, revision-bound request back on first Send.
mod picker;
mod projection;
mod results;
mod workspace;

use crate::theme::Palette;
use bytebite_code_contracts::{
    BranchList, BranchSwitchOutcome as Outcome, BranchTarget, Command, SwitchBranchRequest,
    WorkspaceChoice,
};
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use gpui::{prelude::*, *};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use projection::{Inventory, STALE};
use uuid::Uuid;

pub enum CheckoutEvent {
    Close,
    Switching,
    Choose(Box<Command>, Option<SwitchBranchRequest>),
    Notice(String),
    Pending(Option<SwitchBranchRequest>),
    Ready,
}

impl EventEmitter<CheckoutEvent> for Checkout {}

pub struct Checkout {
    engine: LocalWorkspace,
    target: BranchTarget,
    revision: Option<String>,
    palette: Palette,
    query: Entity<InputState>,
    results: results::Selection,
    _listener: Subscription,
    inventory: Option<Inventory>,
    error: Option<String>,
    preparing: Option<SwitchBranchRequest>,
    confirmation: Option<(SwitchBranchRequest, Vec<String>)>,
    switching: bool,
    submenu: Option<workspace::Branches>,
    menu_focus: Vec<FocusHandle>,
    menu_scroll: ScrollHandle,
    pressed_row: Option<(usize, bool)>,
    menu_trap: FocusHandle,
    list_trap: FocusHandle,
    finished: bool,
}

impl Checkout {
    pub fn new(
        engine: LocalWorkspace,
        target: BranchTarget,
        revision: Option<String>,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search branches"));
        let listener = cx.subscribe(&query, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                this.results.reset();
                cx.notify();
            }
            InputEvent::Blur => this.results.cancel(),
            _ => {}
        });
        let source = engine.clone();
        let address = target.clone();
        let version = revision.clone();
        let job = tokio::task::spawn_blocking(move || {
            Inventory::read(&source, &address, version.as_deref())
        });
        cx.spawn(async move |this, cx| {
            let result = job
                .await
                .unwrap_or_else(|_| Err("Could not read the checkout.".into()));
            let _ = this.update(cx, |this, cx| {
                if this.finished {
                    return;
                }
                match result {
                    Ok(value) => this.inventory = Some(value),
                    Err(message) => this.error = Some(message),
                }
                if let Some(request) = this.preparing.take() {
                    this.begin(request, cx);
                }
                cx.notify();
            });
        })
        .detach();
        Self {
            engine,
            target,
            revision,
            palette,
            query,
            results: results::Selection::default(),
            _listener: listener,
            inventory: None,
            error: None,
            preparing: None,
            confirmation: None,
            switching: false,
            submenu: None,
            menu_focus: vec![cx.focus_handle()],
            menu_scroll: ScrollHandle::new(),
            pressed_row: None,
            menu_trap: cx.focus_handle(),
            list_trap: cx.focus_handle(),
            finished: false,
        }
    }

    pub fn focus_workspace(&self, window: &mut Window, cx: &mut App) {
        if self.target == BranchTarget::Draft {
            self.menu_focus[0].focus(window, cx);
        }
    }

    #[cfg(feature = "driver")]
    pub fn workspace_ready(&self) -> bool {
        self.target == BranchTarget::Draft
            && self.inventory.is_some()
            && !self.switching
            && self.confirmation.is_none()
    }

    #[cfg(feature = "driver")]
    pub fn workspace_list(&self) -> Option<&'static str> {
        self.submenu.map(|list| match list {
            workspace::Branches::Checkout => "checkout",
            workspace::Branches::Base => "base",
        })
    }

    #[cfg(feature = "driver")]
    pub fn workspace_search_focused(&self, window: &Window, cx: &App) -> bool {
        self.workspace_ready()
            && self.submenu.is_some()
            && self.query.focus_handle(cx).is_focused(window)
    }

    pub fn can_close(&self) -> bool {
        !self.switching
    }

    fn finish(&mut self, event: CheckoutEvent, cx: &mut Context<Self>) {
        if self.finished {
            return;
        }
        self.finished = true;
        cx.emit(event);
    }

    /// Only accepts an unconfirmed draft request. A previous dialog can
    /// never authorize a later send, even when the branch name is identical.
    pub fn prepare(&mut self, request: SwitchBranchRequest, cx: &mut Context<Self>) {
        if self.finished
            || self.switching
            || self.preparing.is_some()
            || self.confirmation.is_some()
        {
            return;
        }
        if !projection::launch_matches(&self.target, self.revision.as_deref(), &request) {
            self.finish(CheckoutEvent::Notice(STALE.into()), cx);
        } else if self.inventory.is_none() && self.error.is_none() {
            self.preparing = Some(request);
        } else {
            self.begin(request, cx);
        }
    }

    fn begin(&mut self, request: SwitchBranchRequest, cx: &mut Context<Self>) {
        if self.finished || self.switching {
            return;
        }
        let Some(inventory) = self.inventory.as_ref() else {
            let message = self.error.clone().unwrap_or_else(|| STALE.into());
            self.finish(CheckoutEvent::Notice(message), cx);
            return;
        };
        if let Err(message) = inventory.check(&request) {
            self.finish(CheckoutEvent::Notice(message), cx);
            return;
        }
        let binding = inventory.binding.clone();
        let current = inventory.branches.current.clone();
        let engine = self.engine.clone();
        let action = request.clone();
        self.switching = true;
        cx.emit(CheckoutEvent::Switching);
        self.confirmation = None;
        let job = tokio::task::spawn_blocking(move || binding.switch(&engine, action, current));
        cx.spawn(async move |this, cx| {
            let result = job.await.unwrap_or_else(|_| {
                Err(
                    "The switch could not be verified. Check the working tree before continuing."
                        .into(),
                )
            });
            let _ = this.update(cx, |this, cx| {
                this.switching = false;
                if this.finished {
                    return;
                }
                match result {
                    Ok(Outcome::NeedsConfirmation { working_sessions })
                        if !request.confirmed && !working_sessions.is_empty() =>
                    {
                        this.confirmation = Some((request, working_sessions));
                        cx.notify();
                    }
                    Ok(Outcome::Switched { .. }) => {
                        let event = if this.target == BranchTarget::Draft {
                            CheckoutEvent::Ready
                        } else {
                            CheckoutEvent::Close
                        };
                        this.finish(event, cx);
                    }
                    Ok(Outcome::Refused { message } | Outcome::Interrupted { message })
                    | Err(message) => this.finish(CheckoutEvent::Notice(message), cx),
                    Ok(Outcome::NeedsConfirmation { .. }) => {
                        this.finish(CheckoutEvent::Notice(STALE.into()), cx)
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn pick(&mut self, branch: String, create: bool, cx: &mut Context<Self>) {
        if self.finished || self.switching || self.confirmation.is_some() {
            return;
        }
        if self.choosing_base() {
            self.choose(WorkspaceChoice::NewWorktree { base: branch }, cx);
            return;
        }
        let request = SwitchBranchRequest {
            target: self.target.clone(),
            branch,
            create,
            confirmed: false,
            expected_draft_revision: self.revision.clone(),
        };
        if self.target != BranchTarget::Draft {
            self.begin(request, cx);
            return;
        }
        let Some(inventory) = self.inventory.as_ref() else {
            return;
        };
        if let Err(message) = inventory.check_draft_choice(&request) {
            self.finish(CheckoutEvent::Notice(message), cx);
            return;
        }
        let current = !create && inventory.branches.current.as_ref() == Some(&request.branch);
        let pending = (!current).then_some(request);
        if inventory.binding.choice == WorkspaceChoice::Checkout {
            self.finish(CheckoutEvent::Pending(pending), cx);
        } else {
            self.select_workspace(WorkspaceChoice::Checkout, pending, cx);
        }
    }

    fn choose(&mut self, choice: WorkspaceChoice, cx: &mut Context<Self>) {
        self.select_workspace(choice, None, cx);
    }

    fn select_workspace(
        &mut self,
        choice: WorkspaceChoice,
        pending: Option<SwitchBranchRequest>,
        cx: &mut Context<Self>,
    ) {
        if self.finished
            || self.switching
            || self.confirmation.is_some()
            || self.target != BranchTarget::Draft
        {
            return;
        }
        let (Some(inventory), Some(revision)) = (&self.inventory, &self.revision) else {
            return;
        };
        if !inventory.permits(&choice) {
            self.finish(CheckoutEvent::Notice(STALE.into()), cx);
            return;
        }
        if inventory.binding.choice == choice {
            let event = if choice == WorkspaceChoice::Checkout {
                CheckoutEvent::Pending(None)
            } else {
                CheckoutEvent::Close
            };
            self.finish(event, cx);
            return;
        }
        // The engine revalidates both the exact draft and the registered
        // worktree before publishing DraftChanged. No optimistic selection.
        let command = Command::ChooseDraftWorkspace {
            command_id: Uuid::new_v4().to_string(),
            expected_draft_revision: revision.clone(),
            choice,
        };
        self.finish(CheckoutEvent::Choose(Box::new(command), pending), cx);
    }
}
