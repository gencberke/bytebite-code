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
