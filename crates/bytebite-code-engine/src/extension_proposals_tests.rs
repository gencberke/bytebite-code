//! The `extensions` tool against the real engine (GEN-386): an agent lists and
//! proposes, and only the user's approved change reaches a harness's file.
use super::*;
use bytebite_code_contracts::agent_calls::{AgentExtensions, ExtensionsAction, ExtensionsCall};
use bytebite_code_contracts::{
    ExtensionChange, ExtensionEdit, ExtensionKind, ExtensionProposal, LocalExtension,
    ProposedChange,
};
use bytebite_code_provider::extensions::{
    ConfigWriter, ExtensionSource, Format, Location, WriterKind, endpoint,
};
use serde_json::{Value, json};

pub(super) fn sources(second: bool) -> &'static [ExtensionSource] {
    const WRITER: ConfigWriter = ConfigWriter {
        edit: |text, edit, _| {
            let mut file: Value = serde_json::from_str(text).map_err(|_| "invalid")?;
            match edit {
                ExtensionEdit::AddServer { name, url, .. } => file[name] = json!({ "url": url }),
                ExtensionEdit::RemoveServer { name } => {
                    file.as_object_mut().unwrap().remove(name);
                }
                _ => return Err("unsupported"),
            }
            Ok(file.to_string())
        },
        kind: WriterKind::Servers,
        skill_rules: None,
        identity: None,
    };
    const FORMAT: Format = Format::Config(
        |text| {
            let file: Value = serde_json::from_str(text).ok()?;
            Some(
                file.as_object()?
                    .iter()
                    .map(|(name, server)| LocalExtension {
                        kind: ExtensionKind::McpServer,
                        name: name.clone(),
                        version: None,
                        service: None,
                        skill: None,
                        endpoint: server["url"].as_str().and_then(endpoint),
                        address: None,
                        plain: false,
                        enabled: Some(server["disabled"] != json!(true)),
                    })
                    .collect(),
            )
        },
        Some(WRITER),
    );
    if second {
        &[ExtensionSource(Location::Profile, "second.json", FORMAT)]
    } else {
        &[ExtensionSource(Location::Profile, "first.json", FORMAT)]
    }
}

// Extension mutations use a process-wide try_lock, even across private stores.
static EDITING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
#[path = "skill_guard_tests.rs"]
mod skill_guard_tests;

const URL: &str = "https://api.elevenlabs.io/v1/mcp";

fn call(action: ExtensionsAction, name: &str) -> ExtensionsCall {
    ExtensionsCall {
        action,
        name: Some(name.into()),
        url: (action == ExtensionsAction::AddServer).then(|| URL.into()),
        harnesses: None,
        reason: Some("Record the voiceover.".into()),
    }
}

struct Case {
    fixture: Fixture,
    home: tempfile::TempDir,
    _store: tempfile::TempDir,
}

impl Case {
    async fn new() -> Self {
        let (fixture, store) = checked_fixture().await;
        let home = tempfile::tempdir().unwrap();
        for (file, text) in [
            (
                "first.json",
                r#"{"linear":{"url":"https://mcp.linear.app/mcp","key":"secret"}}"#,
            ),
            ("second.json", "{}"),
        ] {
            std::fs::write(home.path().join(file), text).unwrap();
        }
        *fixture.script.extensions.lock().unwrap() = Some(home.path().canonicalize().unwrap());
        Self {
            fixture,
            home,
            _store: store,
        }
    }

    async fn ask(
        &self,
        token: &str,
        call: ExtensionsCall,
    ) -> Result<AgentExtensions, AgentCallFailure> {
        match self.fixture.call(token, AgentCall::Extensions(call)).await {
            Ok(Some(AgentReply::Extensions(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    fn proposal(&self, session: &str) -> Option<ExtensionProposal> {
        self.fixture
            .engine
            .read_session_control(session)
            .unwrap()
            .extension_proposal
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.home.path().join(name)).unwrap()
    }
}

#[tokio::test]
async fn a_proposal_changes_nothing_until_the_user_applies_it() {
    let case = Case::new().await;
    let engine = &case.fixture.engine;
    let (session, token) = case.fixture.session("hold:setup").await;
    let before = case.file("first.json");

    let list = case
        .ask(&token, call(ExtensionsAction::List, ""))
        .await
        .unwrap();
    let list = serde_json::to_value(list).unwrap();
    assert_eq!(
        list,
        json!({
            "servers": [{ "name": "linear", "used_in": [
                { "harness": "default", "project": false, "enabled": true }
            ] }],
            "harnesses": ["default", "second"],
            "partial": false
        })
    );

    case.ask(&token, call(ExtensionsAction::AddServer, "elevenlabs"))
        .await
        .unwrap();
    let proposal = case.proposal(&session).unwrap();
    assert_eq!(
        proposal.change,
        ProposedChange::AddServer {
            name: "elevenlabs".into(),
            url: URL.into(),
            instances: vec!["default".into()],
        }
    );
    assert_eq!(case.file("first.json"), before);

    // The user applies it to the other harness instead.
    let inventory = engine.extension_inventory().unwrap();
    let target = inventory
        .files
        .iter()
        .find(|file| file.instances == ["second"])
        .unwrap();
    let _editing = EDITING.lock().await;
    engine
        .apply_extension(ExtensionChange {
            id: target.id.clone(),
            revision: target.revision.clone(),
            edit: ExtensionEdit::AddServer {
                name: "elevenlabs".into(),
                url: URL.into(),
                enabled: true,
            },
            proposal: Some(proposal.id.clone()),
        })
        .await
        .unwrap();
    assert_eq!(case.file("first.json"), before);
    assert!(case.file("second.json").contains(URL));
    let added = engine.extension_inventory().unwrap().added_by;
    assert_eq!(added.len(), 1);
    assert!(added.keys().next().unwrap().starts_with("elevenlabs--bb-"));

    engine
        .resolve_extension_proposal(&session, &proposal.id, true)
        .unwrap();
    assert_eq!(case.proposal(&session), None);
    case.fixture.script.release("hold:setup");
}

#[tokio::test]
async fn a_declined_change_is_not_offered_again_in_the_same_turn() {
    let case = Case::new().await;
    let engine = &case.fixture.engine;
    let (session, token) = case.fixture.session("hold:setup").await;
    let add = || call(ExtensionsAction::AddServer, "elevenlabs");
    case.ask(&token, add()).await.unwrap();
    let first = case.proposal(&session).unwrap();

    // The provider's own name stands for each of its instances.
    case.ask(
        &token,
        ExtensionsCall {
            harnesses: Some(vec!["peer".into()]),
            ..add()
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        case.proposal(&session).unwrap().change,
        ProposedChange::AddServer { instances, .. } if instances == ["default", "second"]
    ));

    // A newer proposal replaces it, and a late answer to the old card changes nothing.
    case.ask(&token, call(ExtensionsAction::Remove, "Linear"))
        .await
        .unwrap();
    let second = case.proposal(&session).unwrap();
    assert!(
        matches!(&second.change, ProposedChange::ChangeServer { entries, .. } if entries.len() == 1)
    );
    engine
        .resolve_extension_proposal(&session, &first.id, false)
        .unwrap();
    assert_eq!(case.proposal(&session), Some(second.clone()));

    engine
        .resolve_extension_proposal(&session, &second.id, false)
        .unwrap();
    assert!(
        case.ask(&token, call(ExtensionsAction::Remove, "linear"))
            .await
            .is_err()
    );
    assert_eq!(case.proposal(&session), None);
    case.ask(&token, add()).await.unwrap();

    // Declining something else does not reopen the first answer.
    let third = case.proposal(&session).unwrap();
    engine
        .resolve_extension_proposal(&session, &third.id, false)
        .unwrap();
    for again in [call(ExtensionsAction::Remove, "Linear"), add()] {
        assert!(case.ask(&token, again).await.is_err());
    }
    case.fixture.script.release("hold:setup");
}

#[tokio::test]
async fn unsafe_or_impossible_proposals_are_refused() {
    let case = Case::new().await;
    let (session, token) = case.fixture.session("hold:setup").await;
    let add = |name: &str, url: &str, harness: Option<&str>| ExtensionsCall {
        name: Some(name.into()),
        url: Some(url.into()),
        harnesses: harness.map(|id| vec![id.into()]),
        ..call(ExtensionsAction::AddServer, name)
    };
    for refused in [
        add("elevenlabs", "http://api.elevenlabs.io/v1/mcp", None),
        add("elevenlabs", "https://api.elevenlabs.io/v1/mcp?key=1", None),
        add("bytebite-code", URL, None),
        add("elevenlabs", URL, Some("missing")),
        add("linear", "https://mcp.linear.app/mcp", None),
        call(ExtensionsAction::TurnOff, "unknown"),
        call(ExtensionsAction::TurnOn, "linear"),
    ] {
        assert!(case.ask(&token, refused).await.is_err());
    }
    assert_eq!(case.proposal(&session), None);
    case.fixture.script.release("hold:setup");
}

#[tokio::test]
async fn server_sign_in_rejects_a_replaced_endpoint_until_reviewed_again() {
    let home = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let config = home.path().join("first.json");
    std::fs::write(&config, r#"{"docs":{"url":"https://a.invalid/mcp"}}"#).unwrap();
    let script = Arc::new(Script {
        extensions: Mutex::new(Some(home.path().canonicalize().unwrap())),
        ..Script::default()
    });
    let providers =
        ProviderRegistry::new("default", Arc::new(Peer(script.clone(), false))).unwrap();
    let engine = Engine::open_with_registry(
        workspace.path().to_owned(),
        providers,
        store.path().to_owned(),
    );
    let review = || {
        let file = engine
            .extension_inventory()
            .unwrap()
            .files
            .into_iter()
            .find(|f| f.source == "first.json" && f.instances == ["default"])
            .unwrap();
        (
            bytebite_code_contracts::ServerSignIn {
                instance: "default".into(),
                id: file.id,
                name: "docs".into(),
            },
            file.revision,
        )
    };
    let (request, original) = review();
    std::fs::write(&config, r#"{"docs":{"url":"https://b.invalid/mcp"}}"#).unwrap();
    let (current, fresh) = review();
    assert_eq!(request.id, current.id);
    assert_ne!(original, fresh);
    let error = engine
        .sign_in_to_reviewed_server(request, original)
        .await
        .unwrap_err();
    assert!(
        error.contains("Refresh Extensions") && !error.contains("invalid/mcp"),
        "{error}"
    );
    assert!(script.server_sign_ins.lock().unwrap().is_empty());
    engine
        .sign_in_to_reviewed_server(current, fresh)
        .await
        .unwrap();
    assert_eq!(script.server_sign_ins.lock().unwrap().as_slice(), ["docs"]);
    engine.shutdown().await;
}
