//! What every adapter promises about the app's agent endpoint (GEN-300), run
//! through its scripted provider, a real engine and a real endpoint:
//!
//! - a cold resume gets a new credential, and a reused runtime none;
//! - a credential the provider echoes never reaches history;
//! - a refused server entry costs the tools, not the Turn.
//!
//! Development only: it needs the engine, so adapters may name it only as a
//! development dependency. An adapter says how its scripted provider is
//! staged and read ([`ScriptedAgent`]); what only one provider does stays in
//! that adapter's own tests.
pub mod acp_peer;
mod fixture;
mod scripted;

pub use fixture::{Fixture, wait};
pub use scripted::{ReceivedServer, Scripted, ScriptedAgent, answered_as};

use bytebite_code_contracts::TurnStatus;

/// Two Turns of a new Session on one runtime: it receives the server once and
/// is answered as the Session both times. Returns the Session.
pub async fn a_reused_runtime_gets_no_new_credential<A: ScriptedAgent>(
    scripted: &Scripted<A>,
    fixture: &Fixture,
) -> String {
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Completed);
    fixture.follow(&session, "again");
    assert_eq!(fixture.settled(&session, 1).await, TurnStatus::Completed);
    let servers = A::servers(scripted);
    assert_eq!(servers.len(), 1);
    let first = servers[0].process;
    assert_eq!(
        A::calls(scripted),
        [(first, Ok(session.clone())), (first, Ok(session.clone()))]
    );
    session
}

/// The next Turn after the runtime of [`a_reused_runtime_gets_no_new_credential`]
/// is gone: a new process receives the endpoint's address with a new
/// credential and is answered as the same Session.
pub async fn a_cold_resume_gets_a_new_credential<A: ScriptedAgent>(
    scripted: &Scripted<A>,
    fixture: &Fixture,
    session: &str,
) {
    fixture.follow(session, "resumed");
    let status = fixture.settled(session, 2).await;
    let servers = A::servers(scripted);
    assert_eq!(
        status,
        TurnStatus::Completed,
        "{:?}\nservers {servers:?}\ncalls {:?}",
        fixture.engine.detail(session).unwrap().session.turns.last(),
        A::calls(scripted),
    );
    assert_eq!(servers.len(), 2);
    let [first, second] = [&servers[0], &servers[1]];
    assert_ne!(second.process, first.process);
    assert_eq!(second.server["url"], fixture.endpoint.url());
    assert_ne!(A::token(&first.server), A::token(&second.server));
    assert_eq!(
        A::calls(scripted)[2],
        (second.process, Ok(session.to_owned()))
    );
}

/// The provider echoes its header in a reply, in the Turn's error and, when
/// the next Turn's process dies, on stderr. Each echo arrives with the
/// credential removed.
pub async fn an_echoed_credential_never_reaches_history<A: ScriptedAgent>() {
    let scripted = Scripted::<A>::new("agent-endpoint-leak");
    let fixture = scripted.ready().await;
    let session = fixture.start("first").await;
    assert_eq!(fixture.settled(&session, 0).await, TurnStatus::Failed);
    // The next Turn's process prints the header to stderr and dies.
    fixture.follow(&session, "again");
    fixture.settled(&session, 1).await;
    let credential = A::token(&A::servers(&scripted)[0].server);
    let saved = serde_json::to_string(&fixture.engine.detail(&session).unwrap().session).unwrap();
    assert!(!saved.contains(&credential), "{saved}");
    for echo in [
        "Connected with Bearer bbc_[redacted].",
        "MCP server bytebite-code failed with header Bearer bbc_[redacted]",
        "Error: bytebite-code refused Authorization: Bearer bbc_[redacted]",
    ] {
        assert!(saved.contains(echo), "{echo} missing from {saved}");
    }
    fixture.finish().await;
}

/// The first Turn of `session`, whose provider refused the entry
/// ([`Scripted::refuse_server_entries`]): the app's tools are optional, so it
/// completes, and the refused entry's credential, presented from the
/// runtime's own process, is never accepted.
pub async fn a_refused_server_entry_costs_the_tools_not_the_turn<A: ScriptedAgent>(
    scripted: &Scripted<A>,
    fixture: &Fixture,
    session: &str,
) {
    assert_eq!(fixture.settled(session, 0).await, TurnStatus::Completed);
    assert_eq!(A::refused_entries(scripted), 1);
    let servers = A::servers(scripted);
    assert_eq!(servers.len(), 1, "{servers:?}");
    assert_eq!(A::refused_calls(scripted), [Err(401)]);
}
