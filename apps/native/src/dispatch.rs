//! Workspace selection and configuration must preserve order. Interrupt and
//! human responses cannot wait behind a filesystem read in another session.
use crate::connection;
use async_channel::{Receiver, Sender, bounded};
use bytebite_code_contracts::{Command, CommandReceipt};
use bytebite_code_engine::{Engine, LocalTarget};
use std::future::Future;

type ResultMessage = (String, Result<(CommandReceipt, u32), String>);

type Submission = (Command, Option<LocalTarget>);

#[derive(Clone)]
pub struct Dispatch {
    ordinary: Sender<Submission>,
    control: Sender<Submission>,
}

impl Dispatch {
    pub fn start(engine: Engine) -> (Self, Receiver<ResultMessage>) {
        Self::with(move |(command, target)| connection::dispatch(engine.clone(), command, target))
    }

    fn with<F, T>(dispatch: F) -> (Self, Receiver<ResultMessage>)
    where
        F: Fn(Submission) -> T + Clone + Send + 'static,
        T: Future<Output = Result<(CommandReceipt, u32), String>> + Send + 'static,
    {
        let (receipts, results) = bounded(64);
        let lane = || {
            let (sender, inbox) = bounded::<Submission>(32);
            let results = receipts.clone();
            let dispatch = dispatch.clone();
            tokio::spawn(async move {
                while let Ok(submission) = inbox.recv().await {
                    let token = submission.0.id().to_owned();
                    let result = dispatch(submission).await;
                    if results.send((token, result)).await.is_err() {
                        break;
                    }
                }
            });
            sender
        };
        (
            Self {
                ordinary: lane(),
                control: lane(),
            },
            results,
        )
    }

    fn lane(&self, command: &Command) -> &Sender<Submission> {
        match command {
            Command::Interrupt { .. }
            | Command::StopBackgroundTask { .. }
            | Command::StopAllBackgroundTasks { .. }
            | Command::AnswerRequest { .. }
            | Command::AnswerQuestion { .. }
            | Command::CancelProviderInstall { .. }
            | Command::CancelProviderSignIn { .. } => &self.control,
            _ => &self.ordinary,
        }
    }

    pub fn send(&self, command: Command) -> bool {
        self.submit(command, None)
    }

    pub fn submit(&self, command: Command, target: Option<LocalTarget>) -> bool {
        self.lane(&command).try_send((command, target)).is_ok()
    }

    pub(crate) async fn send_wait(&self, command: Command) {
        let _ = self.lane(&command).send((command, None)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[tokio::test]
    async fn a_blocked_folder_read_does_not_delay_another_sessions_stop() {
        let (gate, release) = bounded(1);
        let (began, started) = bounded(1);
        let (dispatch, replies) = Dispatch::with(move |(command, target)| {
            let release = release.clone();
            let began = began.clone();
            async move {
                if matches!(command, Command::Interrupt { .. }) {
                    assert_eq!(target, Some(LocalTarget::stop("engine")));
                }
                if matches!(command, Command::AddProject { .. }) {
                    began.send(()).await.unwrap();
                    release.recv().await.unwrap();
                }
                Err("test dispatch complete".into())
            }
        });
        assert!(dispatch.send(Command::AddProject {
            command_id: "folder".into(),
            folder: "/blocked".into()
        }));
        started.recv().await.unwrap();
        assert!(dispatch.submit(
            Command::Interrupt {
                command_id: "stop".into(),
                session_id: "b".into(),
                turn_id: "active".into()
            },
            Some(LocalTarget::stop("engine"))
        ));
        let (first, _) = tokio::time::timeout(Duration::from_secs(1), replies.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first, "stop");
        gate.send(()).await.unwrap();
        assert_eq!(replies.recv().await.unwrap().0, "folder");
    }
}
