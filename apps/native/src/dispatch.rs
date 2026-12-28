//! Workspace selection and configuration must preserve order. Interrupt and
//! human responses cannot wait behind a filesystem read in another session.
use crate::connection;
use async_channel::{Receiver, Sender, bounded};
use bytebite_code_contracts::{Command, CommandReceipt};
use bytebite_code_engine::Engine;
use std::future::Future;

type ResultMessage = (String, Result<(CommandReceipt, u32), String>);

pub struct Dispatch {
    pub ordinary: Sender<Command>,
    control: Sender<Command>,
}

impl Dispatch {
    pub fn start(engine: Engine) -> (Self, Receiver<ResultMessage>) {
        Self::with(move |command| connection::dispatch(engine.clone(), command))
    }

    fn with<F, T>(dispatch: F) -> (Self, Receiver<ResultMessage>)
    where
        F: Fn(Command) -> T + Clone + Send + 'static,
        T: Future<Output = Result<(CommandReceipt, u32), String>> + Send + 'static,
    {
        let (receipts, results) = bounded(64);
        let lane = || {
            let (sender, inbox) = bounded::<Command>(32);
            let results = receipts.clone();
            let dispatch = dispatch.clone();
            tokio::spawn(async move {
                while let Ok(command) = inbox.recv().await {
                    let token = command.id().to_owned();
                    let result = dispatch(command).await;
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

    pub fn send(&self, command: Command) -> bool {
        let lane = match &command {
            Command::Interrupt { .. }
            | Command::StopBackgroundTask { .. }
            | Command::StopAllBackgroundTasks { .. }
            | Command::AnswerRequest { .. }
            | Command::AnswerQuestion { .. }
            | Command::CancelProviderInstall { .. }
            | Command::CancelProviderSignIn { .. } => &self.control,
            _ => &self.ordinary,
        };
        lane.try_send(command).is_ok()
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
        let (dispatch, replies) = Dispatch::with(move |command| {
            let release = release.clone();
            let began = began.clone();
            async move {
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
        assert!(dispatch.send(Command::Interrupt {
            command_id: "stop".into(),
            session_id: "b".into(),
            turn_id: "active".into()
        }));
        let (first, _) = tokio::time::timeout(Duration::from_secs(1), replies.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first, "stop");
        gate.send(()).await.unwrap();
        assert_eq!(replies.recv().await.unwrap().0, "folder");
    }
}
