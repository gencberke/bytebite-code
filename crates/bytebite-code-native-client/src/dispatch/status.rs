//! Settings and the status popover address the same installers. Claim a
//! request before enqueueing it, even if the other surface hasn't redrawn.
use super::{Dispatch, LocalTarget};
use bytebite_code_contracts::{Command, CommandReceipt, ProviderUpdates};

#[derive(Clone)]
pub enum StatusAction {
    RefreshUsage,
    RefreshUpdates,
    All(LocalTarget),
    Update {
        instance: String,
        kind: String,
        target: LocalTarget,
    },
    Dismiss {
        instance: String,
        target: LocalTarget,
    },
}

impl StatusAction {
    pub fn update(
        epoch: &str,
        updates: &ProviderUpdates,
        instance: &str,
        kind: &str,
    ) -> Option<Self> {
        Some(Self::Update {
            instance: instance.to_owned(),
            kind: kind.to_owned(),
            target: LocalTarget::provider_updates(epoch, updates, Some(instance))?,
        })
    }

    pub fn all(epoch: &str, updates: &ProviderUpdates) -> Option<Self> {
        LocalTarget::provider_updates(epoch, updates, None).map(Self::All)
    }

    pub fn dismiss(epoch: &str, updates: &ProviderUpdates, instance: &str) -> Option<Self> {
        Some(Self::Dismiss {
            instance: instance.to_owned(),
            target: LocalTarget::provider_updates(epoch, updates, Some(instance))?,
        })
    }

    fn conflicts(&self, next: &Self) -> bool {
        use StatusAction::*;
        match (self, next) {
            (RefreshUsage, RefreshUsage) => true,
            (RefreshUsage, _) | (_, RefreshUsage) => false,
            (Dismiss { instance: a, .. }, Dismiss { instance: b, .. }) => a == b,
            (Dismiss { instance: a, .. }, Update { instance: b, .. })
            | (Update { instance: a, .. }, Dismiss { instance: b, .. }) => a == b,
            (Dismiss { .. }, _) | (_, Dismiss { .. }) => false,
            (Update { kind: a, .. }, Update { kind: b, .. }) => a == b,
            _ => true,
        }
    }

    fn enqueue(&self, dispatch: &Dispatch, command_id: String) -> bool {
        match self {
            Self::RefreshUsage => dispatch.send(
                super::Purpose::Status,
                Command::RefreshUsageLimits {
                    command_id,
                    provider_instance: None,
                },
            ),
            Self::RefreshUpdates => dispatch.send(
                super::Purpose::Status,
                Command::RefreshProviderUpdates { command_id },
            ),
            Self::Update {
                instance, target, ..
            } => dispatch.submit(
                super::Purpose::Status,
                Command::UpdateProviders {
                    command_id,
                    provider_instance: Some(instance.clone()),
                },
                Some(target.clone()),
            ),
            Self::All(target) => dispatch.submit(
                super::Purpose::Status,
                Command::UpdateProviders {
                    command_id,
                    provider_instance: None,
                },
                Some(target.clone()),
            ),
            Self::Dismiss { instance, target } => dispatch.submit(
                super::Purpose::Status,
                Command::DismissProviderUpdate {
                    command_id,
                    provider_instance: instance.clone(),
                },
                Some(target.clone()),
            ),
        }
    }
}

struct Pending {
    token: String,
    action: StatusAction,
    through: Option<u32>,
    automatic: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StatusReceipt {
    Unrelated,
    Handled,
    RetryNotice,
}

pub struct StatusRequests {
    dispatch: Dispatch,
    pending: Vec<Pending>,
    usage_error: Option<String>,
    update_error: Option<String>,
}

impl StatusRequests {
    pub fn new(dispatch: Dispatch) -> Self {
        Self {
            dispatch,
            pending: Vec::new(),
            usage_error: None,
            update_error: None,
        }
    }

    pub fn blocked(&self, action: &StatusAction) -> bool {
        self.pending.iter().any(|p| p.action.conflicts(action))
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn updating(&self) -> bool {
        self.pending
            .iter()
            .any(|p| !matches!(p.action, StatusAction::RefreshUsage))
    }

    pub fn usage_error(&self) -> Option<&str> {
        self.usage_error.as_deref()
    }
    pub fn update_error(&self) -> Option<&str> {
        self.update_error.as_deref()
    }

    fn error_slot(&mut self, action: &StatusAction) -> &mut Option<String> {
        if matches!(action, StatusAction::RefreshUsage) {
            &mut self.usage_error
        } else {
            &mut self.update_error
        }
    }

    pub fn submit(&mut self, action: StatusAction) -> bool {
        self.queue(action, false)
    }

    /// Automatic housekeeping never clears or replaces feedback for a user action.
    pub fn dismiss_success(
        &mut self,
        epoch: &str,
        updates: &ProviderUpdates,
        instance: &str,
    ) -> bool {
        if !updates.entries.iter().any(|entry| {
            entry.provider_instance == instance
                && entry.state == bytebite_code_contracts::ProviderUpdateState::Updated
        }) {
            return false;
        }
        StatusAction::dismiss(epoch, updates, instance)
            .is_some_and(|action| self.queue(action, true))
    }

    fn queue(&mut self, action: StatusAction, automatic: bool) -> bool {
        if self.blocked(&action) {
            return false;
        }
        let token = uuid::Uuid::new_v4().to_string();
        if !action.enqueue(&self.dispatch, token.clone()) {
            if !automatic {
                *self.error_slot(&action) = Some("The application is busy. Try again.".into());
            }
            return false;
        }
        if !automatic {
            *self.error_slot(&action) = None;
        }
        self.pending.push(Pending {
            token,
            action,
            through: None,
            automatic,
        });
        true
    }

    pub fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        waiting: Option<u32>,
    ) -> StatusReceipt {
        let Some(index) = self
            .pending
            .iter()
            .position(|p| p.token == token && p.through.is_none())
        else {
            return StatusReceipt::Unrelated;
        };
        if result
            .as_ref()
            .is_ok_and(|r| r.command_id == token && r.accepted)
        {
            if waiting.is_some() {
                self.pending[index].through = waiting;
            } else {
                self.pending.swap_remove(index);
            }
        } else {
            let failed = self.pending.swap_remove(index);
            if failed.automatic {
                return StatusReceipt::RetryNotice;
            }
            *self.error_slot(&failed.action) = Some(match result {
                Ok(r) if r.command_id == token => r
                    .error
                    .clone()
                    .unwrap_or_else(|| "The request was declined.".into()),
                _ => "Could not confirm this request. Check the latest status before retrying."
                    .into(),
            });
        }
        StatusReceipt::Handled
    }

    pub fn observed(&mut self, sequence: u32, reset: bool) -> bool {
        let before = self.pending.len();
        if reset {
            self.pending.clear();
            self.usage_error = None;
            self.update_error = None;
        } else {
            self.pending
                .retain(|p| p.through.is_none_or(|end| end > sequence));
        }
        reset || before != self.pending.len()
    }
}
