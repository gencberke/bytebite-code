use crate::{Fixture, wait};
use bytebite_code_engine::Engine;
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::liveness::kill_process;
use serde_json::Value;
use std::{
    marker::PhantomData,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tempfile::TempDir;

/// One adapter with its scripted provider, and how that provider journals
/// what it received and did.
pub trait ScriptedAgent: Sized {
    /// How long one step may take before a test fails.
    const DEADLINE: Duration;
    /// The model and effort to choose, where the default is not used.
    const SELECTION: Option<(&'static str, Option<&'static str>)>;

    /// Stage the scripted CLI in `control`, where it keeps its journals.
    fn stage(control: &Path, scenario: &str) -> PathBuf;
    /// The adapter on the staged CLI.
    fn provider(executable: PathBuf) -> Arc<dyn Provider>;
    /// The app's server entry each conversation opened with, in order.
    fn servers(scripted: &Scripted<Self>) -> Vec<ReceivedServer>;
    /// The credential in a server entry.
    fn token(server: &Value) -> String;
    /// Each call the conversations made: its process and [`answered_as`].
    fn calls(scripted: &Scripted<Self>) -> Vec<(u64, Result<String, u64>)>;
    /// How many entries the provider refused.
    fn refused_entries(scripted: &Scripted<Self>) -> usize;
    /// What each call with a refused entry's credential was answered.
    fn refused_calls(scripted: &Scripted<Self>) -> Vec<Result<String, u64>>;
}

/// The app's server entry as one provider process received it.
#[derive(Debug)]
pub struct ReceivedServer {
    pub process: u64,
    /// Null where the conversation opened without the app's tools.
    pub server: Value,
}

/// The Session the endpoint answered a scripted `capabilities` call as, or
/// the HTTP status when it refused.
pub fn answered_as(reply: &Value) -> Result<String, u64> {
    reply["body"]["result"]["structuredContent"]["caller"]["session_id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| reply["status"].as_u64().unwrap_or(0))
}

/// A scripted provider in a disposable directory, and the journals it keeps.
pub struct Scripted<A> {
    pub root: TempDir,
    pub control: PathBuf,
    workspace: PathBuf,
    executable: PathBuf,
    agent: PhantomData<A>,
}

impl<A: ScriptedAgent> Scripted<A> {
    pub fn new(scenario: &str) -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let control = root.path().join("control");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::create_dir_all(&control).unwrap();
        let executable = A::stage(&control, scenario);
        Self {
            root,
            control,
            workspace,
            executable,
            agent: PhantomData,
        }
    }

    /// An engine on this directory's store, with its own endpoint.
    pub fn open(&self) -> Fixture {
        let engine = Engine::open(
            self.workspace.clone(),
            A::provider(self.executable.clone()),
            self.root.path().join("store"),
        );
        Fixture::open(engine, A::DEADLINE)
    }

    /// [`Scripted::open`] with the provider checked and its model chosen.
    pub async fn ready(&self) -> Fixture {
        let fixture = self.open();
        fixture.ready(A::SELECTION).await;
        fixture
    }

    /// From here on the provider refuses the request that carries the entry.
    pub fn refuse_server_entries(&self) {
        std::fs::write(self.control.join("refuse-agent-server"), "").unwrap();
    }

    /// Kill the process that received the first entry and wait until the
    /// engine released it.
    pub async fn lose_process(&self) {
        assert!(kill_process(A::servers(self)[0].process as u32));
        wait(A::DEADLINE, || self.owned_runtimes() == 0).await;
    }

    pub fn journal(&self, name: &str) -> Vec<Value> {
        std::fs::read_to_string(self.control.join(name))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    fn owned_runtimes(&self) -> u32 {
        let store = self.root.path().join("store/history.sqlite3");
        rusqlite::Connection::open(store)
            .unwrap()
            .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
            .unwrap()
    }
}
