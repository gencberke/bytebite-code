//! Admission for the window's command lane. Receipt owners retain their own tokens.
pub mod configuration;
mod tasks;

use crate::{
    dispatch::{Dispatch, Purpose},
    notices::{NoticeSink, Notices},
    workspace_access::{LocalTarget, retry::Retry},
};
use bytebite_code_contracts::Command;
use configuration::Configuration;
use gpui::{App, Context, Entity};
use std::collections::HashSet;
use tasks::TaskStops;

pub struct Submissions {
    dispatch: Dispatch,
    notices: Entity<Notices>,
    archives: HashSet<String>,
    pub online: bool,

    pub configuration: Configuration,
    pub task_stops: TaskStops,
}

const BUSY: &str = "The engine is busy or disconnected. Nothing was sent.";

fn valid_purpose(purpose: Purpose, command: &Command, observed: bool) -> bool {
    use Purpose::*;
    match command {
        Command::StopBackgroundTask { .. } => purpose == StopTask,
        // "Stop tasks and send" belongs to the observed queue. Only closing a
        // Side chat waits for the unqualified stop-all receipt.
        Command::StopAllBackgroundTasks { .. } => {
            purpose == if observed { Queue } else { StopAllTasks }
        }
        Command::Interrupt { .. } => purpose == Stop,
        _ => {
            !matches!(purpose, StopTask | StopAllTasks | Stop)
                && Configuration::accepts(command, purpose)
        }
    }
}

impl Submissions {
    pub fn new(dispatch: Dispatch, notices: Entity<Notices>) -> Self {
        Self {
            dispatch,
            notices,
            online: true,
            archives: HashSet::new(),
            configuration: Configuration::default(),
            task_stops: TaskStops::default(),
        }
    }

    pub fn closing(&self) -> bool {
        self.dispatch.closing()
    }

    pub fn set_closing(&self, closing: bool) {
        self.dispatch.set_closing(closing);
    }

    #[cfg(feature = "driver")]
    pub fn driver(&self) -> &Dispatch {
        &self.dispatch
    }

    pub fn archive_changed(&mut self, session: &str, open: bool) {
        if open {
            self.archives.insert(session.to_owned());
        } else {
            self.archives.remove(session);
        }
    }

    // Settings and an observed archive restore can use the local engine during
    // a subscription gap. The initiating surface owns any refusal.
    pub fn local(&self, purpose: Purpose, command: Command, target: Option<LocalTarget>) -> bool {
        matches!(
            purpose,
            Purpose::Preferences
                | Purpose::SidebarSetting { preferences: true }
                | Purpose::ArchiveTrayRestore
        ) && valid_purpose(purpose, &command, target.is_some())
            && self.dispatch.submit(purpose, command, target)
    }

    pub fn passive(&self, purpose: Purpose, command: Command) -> bool {
        self.online
            && matches!(purpose, Purpose::Other | Purpose::Selection)
            && valid_purpose(purpose, &command, false)
            && self.dispatch.send(purpose, command)
    }

    pub fn retry(&self, pending: &mut Retry) -> bool {
        self.online && !self.dispatch.closing() && pending.submit(&self.dispatch)
    }

    pub fn initial_provider(&mut self, command: Command) -> bool {
        let token = command.id().to_owned();
        if self
            .try_submit(Purpose::InitialProvider, command, None)
            .is_err()
        {
            self.configuration.cancel_initial(&token);
            return false;
        }
        true
    }

    fn send_observed(
        &mut self,
        purpose: Purpose,
        command: Command,
        target: Option<LocalTarget>,
        cx: &mut App,
    ) -> bool {
        let token = command.id().to_owned();
        if let Command::StopBackgroundTask {
            session_id,
            task_id,
            ..
        } = &command
            && !self.task_stops.begin(&token, session_id, task_id)
        {
            return false;
        }
        let result = self.try_submit(purpose, command, target);
        if let Err(message) = result {
            self.task_stops.refused(&token);
            self.configuration.rejected(&token);
            self.notices.show(message.into(), cx);
        }
        result.is_ok()
    }

    fn try_submit(
        &mut self,
        purpose: Purpose,
        command: Command,
        target: Option<LocalTarget>,
    ) -> Result<(), &'static str> {
        if !valid_purpose(purpose, &command, target.is_some()) {
            return Err(BUSY);
        }
        if !matches!(
            &command,
            Command::SelectSession { .. } | Command::RestoreSession { .. }
        ) && command
            .session_id()
            .is_some_and(|id| self.archives.contains(id))
        {
            return Err("This session is archived. Restore it first.");
        }
        self.configuration.begin(&command)?;
        // A broken event subscription must not strand a running provider.
        let stop = target.is_some() && matches!(&command, Command::Interrupt { .. });
        if (!self.online && !stop) || !self.dispatch.submit(purpose, command, target) {
            Err(BUSY)
        } else {
            Ok(())
        }
    }
}

pub trait Submit {
    fn send<V: 'static>(&self, purpose: Purpose, command: Command, cx: &mut Context<V>) -> bool;
    fn send_observed<V: 'static>(
        &self,
        purpose: Purpose,
        command: Command,
        target: Option<LocalTarget>,
        cx: &mut Context<V>,
    ) -> bool;
}

impl Submit for Entity<Submissions> {
    fn send<V: 'static>(&self, purpose: Purpose, command: Command, cx: &mut Context<V>) -> bool {
        self.send_observed(purpose, command, None, cx)
    }
    fn send_observed<V: 'static>(
        &self,
        purpose: Purpose,
        command: Command,
        target: Option<LocalTarget>,
        cx: &mut Context<V>,
    ) -> bool {
        let sent = self.update(cx, |submissions, cx| {
            submissions.send_observed(purpose, command, target, cx)
        });
        cx.notify();
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_or_configuration_cannot_bypass_its_receipt_owner() {
        use Purpose::*;
        let task = Command::StopBackgroundTask {
            command_id: "stop".into(),
            session_id: "session".into(),
            task_id: "task".into(),
        };
        assert!(!valid_purpose(Other, &task, false));
        assert!(valid_purpose(StopTask, &task, false));
        let all = Command::StopAllBackgroundTasks {
            command_id: "all".into(),
            session_id: "session".into(),
        };
        assert!(valid_purpose(Queue, &all, true));
        assert!(!valid_purpose(StopAllTasks, &all, true));
        assert!(valid_purpose(StopAllTasks, &all, false));
        assert!(!valid_purpose(Queue, &all, false));
        let project = Command::AddProject {
            command_id: "add".into(),
            folder: "project".into(),
        };
        assert!(!valid_purpose(InitialProvider, &project, false));
        assert!(!valid_purpose(Preferences, &project, false));
        assert!(valid_purpose(WorkSettings, &project, false));
    }
}
