use serde_json::json;
use sphyrna_contracts::{Command, ConnectionEvent, Snapshot};

#[test]
fn serde_tags_and_sequence_stay_javascript_compatible() {
    // Named seam risk: enum field casing or bigint serialization can compile on both
    // sides while breaking IPC at runtime. Native tests exercise the ordinary values.
    let wire = json!({"kind": "interrupt", "commandId": "c1", "sessionId": "s1", "turnId": "t1"});
    let command: Command = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap(), wire);
    assert_eq!(
        serde_json::to_value(ConnectionEvent::ResyncRequired).unwrap(),
        json!({"kind": "resyncRequired"})
    );
    assert_eq!(
        serde_json::to_value(Snapshot {
            storage: None,
            sequence: u32::MAX,
            sessions: vec![],
            setup: None
        })
        .unwrap(),
        json!({"storage":null, "sequence": 4294967295_u32, "sessions": [], "setup":null})
    );
}

#[test]
fn entity_updates_keep_their_discriminators_and_fragment_boundary() {
    use sphyrna_contracts::EngineEvent;
    let model = json!({"provider":"Codex","model":"fixture","effort":"medium"});
    let cases = [
        json!({"kind":"sessionChanged","session":{"id":"s","title":"title","workspace":"/folder","provider":"Codex","providerInstance":"default","providerConversationReference":null,"createdAtMs":1.0,"lastActivityAtMs":2.0,"latestTurnStatus":"working","latestModelSelection":model,"pendingRequests":1}}),
        json!({"kind":"turnChanged","sessionId":"s","turn":{"id":"t","sessionId":"s","position":0,"modelSelection":model,"runtimeMode":"workspace-write/on-request","status":"working","error":null,"startedAtMs":1.0,"settledAtMs":null}}),
        json!({"kind":"itemChanged","sessionId":"s","item":{"id":"i","sessionId":"s","turnId":"t","position":3,"completed":false,"kind":"assistantMessage","text":"","createdAtMs":1.0,"providerReference":"native","work":null}}),
        json!({"kind":"requestChanged","sessionId":"s","request":{"id":"r","turnId":"t","providerReference":"7","itemId":"i","title":"Approval","subject":"command","isCommand":true,"reason":"reason","scope":"once","details":"","options":[],"status":"pending","selectedOption":null,"responseSubmitted":false,"uncertain":false}}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"text","fragment":"next"}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"output","fragment":"next output"}),
        json!({"kind":"draftChanged","setup":null}),
        json!({"kind":"storageChanged","storage":{"path":"/history.sqlite3","error":"write failed"}}),
    ];
    for update in cases {
        let wire = json!({"sequence":42,"update":update});
        let event: EngineEvent = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(event).unwrap(), wire);
    }
}
