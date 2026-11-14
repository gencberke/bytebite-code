use serde_json::json;
use sphyrna_contracts::{
    Command, ConnectionEvent, ProviderCapabilities, SettingsSnapshot, Snapshot,
};

#[test]
fn serde_tags_and_sequence_stay_javascript_compatible() {
    // Named seam risk: enum field casing or bigint serialization can compile on both
    // sides while breaking IPC at runtime. Native tests exercise the ordinary values.
    let wire = json!({"kind": "interrupt", "commandId": "c1", "sessionId": "s1", "turnId": "t1"});
    for wire in [
        wire,
        json!({"kind":"sendMessage","commandId":"c2","sessionId":"s1","text":"next"}),
        json!({"kind":"acknowledgeVersion","commandId":"c3","providerInstance":"default","version":"0.168.0"}),
        json!({"kind":"configure","commandId":"c4","workspace":"/w","projectId":null,"model":null,"effort":null}),
        json!({"kind":"addProject","commandId":"1","folder":"/w"}),
        json!({"kind":"renameProject","commandId":"2","projectId":"p","name":"P"}),
        json!({"kind":"pinProject","commandId":"3","projectId":"p","pinned":true}),
        json!({"kind":"moveProject","commandId":"4","projectId":"p","position":0}),
        json!({"kind":"removeProject","commandId":"5","projectId":"p"}),
        json!({"kind":"renameSession","commandId":"6","sessionId":"s","title":"S"}),
        json!({"kind":"pinSession","commandId":"7","sessionId":"s","pinned":true}),
        json!({"kind":"markSession","commandId":"8","sessionId":"s","unread":true}),
        json!({"kind":"deleteSession","commandId":"9","sessionId":"s"}),
        json!({"kind":"promoteFolder","commandId":"10","folder":"/w"}),
        json!({"kind":"selectSession","commandId":"11","sessionId":null}),
        json!({"kind":"saveSetting","commandId":"12","setting":{"key":"key","value":null}}),
        json!({"kind":"clearSetting","commandId":"13","key":"key"}),
        json!({"kind":"queueMessage","commandId":"12","sessionId":"s","text":"next","modelSelection":{"provider":"fake","model":"m","effort":null}}),
        json!({"kind":"removeQueuedMessage","commandId":"13","sessionId":"s","messageId":"q"}),
        json!({"kind":"pauseQueue","commandId":"14","sessionId":"s"}),
        json!({"kind":"resumeQueue","commandId":"15","sessionId":"s"}),
        json!({"kind":"answerQuestion","commandId":"16","sessionId":"s","requestId":"r","answers":[{"questionId":"q","optionIds":["o"],"text":""}]}),
        json!({"kind":"recheckProvider","commandId":"17","providerInstance":"codex-a"}),
    ] {
        let command: Command = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(command).unwrap(), wire);
    }
    assert_eq!(
        serde_json::to_value(ConnectionEvent::ResyncRequired).unwrap(),
        json!({"kind": "resyncRequired"})
    );
    let settings = json!({"sequence":42,"settings":[{"key":"key","value":null}]});
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<SettingsSnapshot>(settings.clone()).unwrap())
            .unwrap(),
        settings
    );
    let capabilities = json!({"continuation":true,"interrupt":true,"approvals":true,"steering":false,"questions":false,"rollback":false,"fork":false,"attachments":false});
    assert_eq!(
        serde_json::to_value(
            serde_json::from_value::<ProviderCapabilities>(capabilities.clone()).unwrap()
        )
        .unwrap(),
        capabilities
    );
    assert_eq!(
        serde_json::to_value(Snapshot {
            provider_checks: vec![],
            projects: vec![],
            storage: None,
            runtime_recovery_error: None,
            sequence: u32::MAX,
            sessions: vec![],
            setup: None
        })
        .unwrap(),
        json!({"providerChecks":[],"projects":[],"runtimeRecoveryError":null,"storage":null, "sequence": 4294967295_u32, "sessions": [], "setup":null})
    );
}

#[test]
fn entity_updates_keep_their_discriminators_and_fragment_boundary() {
    use sphyrna_contracts::EngineEvent;
    let model = json!({"provider":"Codex","model":"fixture","effort":"medium"});
    let cases = [
        json!({"kind":"providerCheckChanged","check":{"providerInstance":"codex-a","provider":"Codex","capabilities":{"continuation":true,"interrupt":true,"approvals":true,"steering":false,"questions":false,"rollback":false,"fork":false,"attachments":false},"checkRequired":true,"checking":false,"availability":null,"lastSuccessfulCatalog":{"version":"1.0","models":[{"id":"m","label":"Model","efforts":["medium"],"defaultEffort":"medium","isDefault":true}]},"error":"not signed in"}}),
        json!({"kind":"providerCheckChanged","check":{"providerInstance":"codex-b","provider":"Codex","capabilities":{"continuation":false,"interrupt":false,"approvals":false,"steering":false,"questions":false,"rollback":false,"fork":false,"attachments":false},"checkRequired":true,"checking":true,"availability":null,"lastSuccessfulCatalog":null,"error":null}}),
        json!({"kind":"settingChanged","setting":{"key":"key","value":null}}),
        json!({"kind":"settingRemoved","key":"key"}),
        json!({"kind":"sessionChanged","session":{"id":"s","title":"title","workspace":"/folder","provider":"Codex","providerInstance":"default","providerConversationReference":null,"continuationUnavailableReason":null,"createdAtMs":1.0,"lastActivityAtMs":2.0,"latestTurnStatus":"working","latestModelSelection":model,"pendingRequests":1,"projectId":null,"pinned":false,"unread":false,"queue":{"entries":[],"paused":false,"pauseReason":null}}}),
        json!({"kind":"projectChanged","project":{"id":"p","name":"P","root":"/folder","pinned":false,"position":0}}),
        json!({"kind":"projectRemoved","projectId":"p"}),
        json!({"kind":"sessionRemoved","sessionId":"s"}),
        json!({"kind":"turnChanged","sessionId":"s","turn":{"id":"t","sessionId":"s","position":0,"modelSelection":model,"runtimeMode":"workspace-write/on-request","status":"working","error":null,"startedAtMs":1.0,"settledAtMs":null}}),
        json!({"kind":"itemChanged","sessionId":"s","item":{"id":"i","sessionId":"s","turnId":"t","position":3,"completed":false,"kind":"assistantMessage","text":"","createdAtMs":1.0,"providerReference":"native","work":null}}),
        json!({"kind":"requestChanged","sessionId":"s","request":{"id":"r","turnId":"t","providerReference":"7","itemId":"i","title":"Approval","subject":"command","isCommand":true,"reason":"reason","scope":"once","details":"","options":[],"status":"pending","selectedOption":null,"responseSubmitted":false,"uncertain":false,"question":null}}),
        json!({"kind":"requestChanged","sessionId":"s","request":{"id":"r2","turnId":"t","providerReference":"native-question","itemId":null,"title":"Question","subject":"","isCommand":false,"reason":"","scope":"","details":"","options":[],"status":"pending","selectedOption":null,"responseSubmitted":false,"uncertain":false,"question":{"questions":[{"id":"q","header":"Header","prompt":"Pick","options":[{"id":"o1","label":"One","description":"Detail"},{"id":"o2","label":"Two"}],"multiSelect":true,"allowFreeText":true,"optional":false}],"answers":null}}}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"text","fragment":"next","trimStartBytes":0}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"output","fragment":"next output","trimStartBytes":6}),
        json!({"kind":"draftChanged","setup":null}),
        json!({"kind":"runtimeRecoveryChanged","error":"Recovering owned runtimes"}),
        json!({"kind":"storageChanged","storage":{"path":"/history.sqlite3","error":"write failed"}}),
    ];
    for update in cases {
        let wire = json!({"sequence":42,"update":update});
        let event: EngineEvent = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(event).unwrap(), wire);
    }
}
