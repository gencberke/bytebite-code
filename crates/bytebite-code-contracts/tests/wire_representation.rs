use bytebite_code_contracts::{
    AttachedMessageTarget, Command, CommandReceipt, CommandRefusal, ConnectionEvent, EngineUpdate,
    ProviderCapabilities, ProviderUpdates, SettingsSnapshot, Snapshot,
};
use serde_json::json;

#[test]
fn serde_tags_and_sequence_stay_javascript_compatible() {
    // Named seam risk: enum field casing or bigint serialization can compile on both
    // sides while breaking IPC at runtime. Native tests exercise the ordinary values.
    let wire = json!({"kind": "interrupt", "commandId": "c1", "sessionId": "s1", "turnId": "t1"});
    for wire in [
        wire,
        json!({"kind":"sendMessage","commandId":"c2","sessionId":"s1","text":"next"}),
        json!({"kind":"configure","commandId":"c4","workspace":"/w","projectId":null,"model":null,"effort":null}),
        json!({"kind":"addProject","commandId":"1","folder":"/w"}),
        json!({"kind":"renameProject","commandId":"2","projectId":"p","name":"P"}),
        json!({"kind":"pinProject","commandId":"3","projectId":"p","pinned":true}),
        json!({"kind":"moveProject","commandId":"4","projectId":"p","position":0}),
        json!({"kind":"removeProject","commandId":"5","projectId":"p"}),
        json!({"kind":"renameSession","commandId":"6","sessionId":"s","title":"S"}),
        json!({"kind":"pinSession","commandId":"7","sessionId":"s","pinned":true}),
        json!({"kind":"markSession","commandId":"8","sessionId":"s","unread":true}),
        json!({"kind":"deleteSession","commandId":"9","sessionId":"s","removeWorktree":false}),
        json!({"kind":"promoteFolder","commandId":"10","folder":"/w"}),
        json!({"kind":"selectSession","commandId":"11","sessionId":null}),
        json!({"kind":"saveSetting","commandId":"12","setting":{"key":"key","value":null}}),
        json!({"kind":"clearSetting","commandId":"13","key":"key"}),
        json!({"kind":"configureSessionModel","commandId":"18","sessionId":"s","expectedProviderInstance":"codex-a","expectedCatalogRevision":"rev","modelSelection":{"provider":"Codex","model":"fixture","effort":"medium"}}),
        json!({"kind":"steerTurn","commandId":"steer","sessionId":"s","expectedTurnId":"t","expectedProviderInstance":"codex","text":"guidance"}),
        json!({"kind":"steerQueuedMessage","commandId":"promote","sessionId":"s","expectedTurnId":"t","expectedProviderInstance":"codex","messageId":"q"}),
        json!({"kind":"queueMessage","commandId":"12","sessionId":"s","text":"next","modelSelection":{"provider":"fake","model":"m","effort":null}}),
        json!({"kind":"removeQueuedMessage","commandId":"13","sessionId":"s","messageId":"q"}),
        json!({"kind":"pauseQueue","commandId":"14","sessionId":"s"}),
        json!({"kind":"resumeQueue","commandId":"15","sessionId":"s"}),
        json!({"kind":"answerQuestion","commandId":"16","sessionId":"s","requestId":"r","answers":[{"questionId":"q","optionIds":["o"],"text":""}]}),
        json!({"kind":"addProviderProfile","commandId":"profile","config":{"driver":"claude","displayName":"Work","configHome":"/config","executablePath":null}}),
        json!({"kind":"removeProvider","commandId":"remove","providerInstance":"claude"}),
        json!({"kind":"restoreProvider","commandId":"restore","providerInstance":"claude"}),
        json!({"kind":"recheckProvider","commandId":"17","providerInstance":"codex-a"}),
        json!({"kind":"refreshProviderUpdates","commandId":"refresh-releases"}),
    ] {
        let command: Command = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(command).unwrap(), wire);
    }
    for state in ["checking", "current", "unavailable"] {
        let wire = json!({"kind":"providerUpdatesChanged","updates":{"checksEnabled":false,"checkState":state,"entries":[],"manualCommands":[]}});
        let update: EngineUpdate = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(update).unwrap(), wire);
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
            background_task_sessions: None,
            background_agent_sessions: None,
            provider_updates: ProviderUpdates {
                checks_enabled: true,
                check_state: None,
                entries: vec![],
                manual_commands: vec![],
            },
            provider_profiles: vec![],
            removed_providers: vec![],
            restart_continuations: vec![],
            epoch: "run-1".into(),
            provider_checks: vec![],
            usage_limits: vec![],
            command_catalogs: vec![],
            projects: vec![],
            storage: None,
            runtime_recovery_error: None,
            runtime_cleaning: false,
            sequence: u32::MAX,
            sessions: vec![],
            draft: None
        })
        .unwrap(),
        json!({"providerUpdates":{"checksEnabled":true,"entries":[],"manualCommands":[]},"providerProfiles":[],"removedProviders":[],"restartContinuations":[],"epoch":"run-1","providerChecks":[],"usageLimits":[],"commandCatalogs":[],"projects":[],"runtimeRecoveryError":null,"runtimeCleaning":false,"storage":null, "sequence": 4294967295_u32, "sessions": [], "draft":null})
    );
}

#[test]
fn first_messages_carry_the_draft_revision_and_accept_older_payloads() {
    for wire in [
        json!({"kind":"startSession","commandId":"s","text":"hi","expectedDraftRevision":"rev"}),
        json!({"kind":"submitAttachedMessage","commandId":"a","target":{"kind":"draft","expectedDraftRevision":"rev"},"text":"","attachmentIds":["x"]}),
    ] {
        let command: Command = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(command).unwrap(), wire);
    }
    // Payloads from before the field existed still read as an unchecked first message.
    let older: Command =
        serde_json::from_value(json!({"kind":"startSession","commandId":"s","text":"hi"})).unwrap();
    assert_eq!(
        older,
        Command::StartSession {
            command_id: "s".into(),
            text: "hi".into(),
            expected_draft_revision: None,
        }
    );
    let older: AttachedMessageTarget = serde_json::from_value(json!({"kind":"draft"})).unwrap();
    assert_eq!(
        older,
        AttachedMessageTarget::Draft {
            expected_draft_revision: None
        }
    );
}

#[test]
fn entity_updates_keep_their_discriminators_and_fragment_boundary() {
    use bytebite_code_contracts::EntityUpdate;
    let model = json!({"provider":"Codex","model":"fixture","effort":"medium"});
    let cases = [
        json!({"kind":"providerCheckChanged","check":{"workModeCatalog":null,"providerInstance":"codex-a","provider":"Codex","capabilities":{"continuation":true,"interrupt":true,"approvals":true,"steering":false,"questions":false,"rollback":false,"fork":false,"attachments":false},"checkRequired":true,"checking":false,"availability":null,"lastSuccessfulCatalog":{"version":"1.0","models":[{"id":"m","label":"Model","efforts":["medium"],"defaultEffort":"medium","isDefault":true}]},"error":"not signed in"}}),
        json!({"kind":"providerCheckChanged","check":{"workModeCatalog":null,"providerInstance":"codex-b","provider":"Codex","capabilities":{"continuation":false,"interrupt":false,"approvals":false,"steering":false,"questions":false,"rollback":false,"fork":false,"attachments":false},"checkRequired":true,"checking":true,"availability":null,"lastSuccessfulCatalog":null,"error":null}}),
        json!({"kind":"settingChanged","setting":{"key":"key","value":null}}),
        json!({"kind":"settingRemoved","key":"key"}),
        json!({"kind":"sessionChanged","session":{"nextWorkModes":null,"id":"s","title":"title","workspace":"/folder","provider":"Codex","providerInstance":"default","providerConversationReference":null,"continuationUnavailableReason":null,"createdAtMs":1.0,"lastActivityAtMs":2.0,"latestTurnStatus":"working","latestTurnPreview":"A short reply","latestModelSelection":model,"pendingRequests":1,"pendingQuestions":0,"projectId":null,"pinned":false,"unread":false,"queue":{"entries":[],"paused":false,"pauseReason":null}}}),
        json!({"kind":"projectChanged","project":{"id":"p","name":"P","root":"/folder","pinned":false,"position":0}}),
        json!({"kind":"projectRemoved","projectId":"p"}),
        json!({"kind":"sessionRemoved","sessionId":"s"}),
        json!({"kind":"turnChanged","sessionId":"s","turn":{"origin":"user","workModes":null,"id":"t","sessionId":"s","position":0,"modelSelection":model,"resolvedModel":null,"runtimeMode":"workspace-write/on-request","status":"working","error":null,"startedAtMs":1.0,"settledAtMs":null}}),
        json!({"kind":"itemChanged","sessionId":"s","item":{"id":"i","sessionId":"s","turnId":"t","position":3,"completed":false,"kind":"assistantMessage","text":"","createdAtMs":1.0,"providerReference":"native","work":null}}),
        json!({"kind":"requestChanged","sessionId":"s","request":{"id":"r","turnId":"t","providerReference":"7","itemId":"i","title":"Approval","subject":"command","isCommand":true,"reason":"reason","scope":"once","details":"","options":[],"status":"pending","selectedOption":null,"responseSubmitted":false,"uncertain":false,"question":null}}),
        json!({"kind":"requestChanged","sessionId":"s","request":{"id":"r2","turnId":"t","providerReference":"native-question","itemId":null,"title":"Question","subject":"","isCommand":false,"reason":"","scope":"","details":"","options":[],"status":"pending","selectedOption":null,"responseSubmitted":false,"uncertain":false,"question":{"questions":[{"id":"q","header":"Header","prompt":"Pick","options":[{"id":"o1","label":"One","description":"Detail"},{"id":"o2","label":"Two"}],"multiSelect":true,"allowFreeText":true,"optional":false}],"answers":null}}}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"text","fragment":"next","trimStartBytes":0}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"output","fragment":"next output","trimStartBytes":6}),
        json!({"kind":"draftChanged","draft":null}),
        json!({"kind":"runtimeRecoveryChanged","error":"Recovering owned runtimes"}),
        json!({"kind":"storageChanged","storage":{"path":"/history.sqlite3","error":"write failed","fault":"writeFailed"}}),
    ];
    for update in cases {
        if update["kind"] == "sessionChanged" {
            let mut legacy = update.clone();
            let session = legacy["session"].as_object_mut().unwrap();
            session.remove("pendingQuestions");
            session.remove("latestTurnPreview");
            let parsed: EntityUpdate = serde_json::from_value(legacy).unwrap();
            assert!(matches!(parsed, EntityUpdate::SessionChanged {session}
                    if session.pending_questions == 0 && session.latest_turn_preview.is_none()));
        }
        let value: EntityUpdate = serde_json::from_value(update.clone()).unwrap();
        assert_eq!(serde_json::to_value(value).unwrap(), update);
    }
}

#[test]
fn paged_updates_preserve_wire_tags_and_revision_fields() {
    use bytebite_code_contracts::{EngineEvent, EngineUpdate};
    let text = json!({"preview":"a","complete":true,"byteLength":"1","textRef":{"id":"text-id","revision":"epoch:rev"}});
    let item = json!({"id":"i","sessionId":"s","turnId":"t","position":0,"kind":"userMessage","completed":true,"createdAtMs":1.0,"text":text,"work":null});
    let turn = json!({"origin":"user","id":"t","sessionId":"s","position":0,"status":"working","startedAtMs":1.0,"settledAtMs":null,"modelProvider":text,"modelId":text,"modelEffort":null,"resolvedModel":null,"runtimeMode":text,"error":null,"userMessage":item,"finalAssistantMessage":null,"itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,"hasUnfinishedContent":false,"hasUnfinishedMessageContent":false});
    let receipt = json!({"id":"r","turnId":"t","itemId":null,"position":0,"status":"expired","isQuestion":true,"hasSelectedOption":false,"responseSubmitted":true,"uncertain":true,"title":text,"subject":text,"selectedOptionLabel":null,"questionCount":1,"hasAnswers":true});
    for wire in [
        json!({"kind":"turnChanged","sessionId":"s","turn":turn}),
        json!({"kind":"itemChanged","sessionId":"s","item":item}),
        json!({"kind":"requestChanged","sessionId":"s","request":null,"history":receipt}),
        json!({"kind":"contentAppended","sessionId":"s","itemId":"i","field":"output","previousRevision":"epoch:old","value":text,"fragment":"a","trimStartBytes":2,"outputDroppedBytes":9}),
        json!({"kind":"sessionControlChanged","sessionId":"s","runtimePresent":true}),
    ] {
        let update: EngineUpdate = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&update).unwrap(), wire);
        let event = EngineEvent {
            sequence: 42,
            update,
        };
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            json!({"sequence":42,"update":wire})
        );
    }
}

#[test]
fn title_model_setting_round_trips_without_provider_credentials_or_extra_fields() {
    use bytebite_code_contracts::TitleModelSelection;
    let model = json!({"providerInstance":"claude-work","model":"haiku","effort":null});
    let selection: TitleModelSelection = serde_json::from_value(model.clone()).unwrap();
    assert_eq!(serde_json::to_value(selection).unwrap(), model);
    assert!(serde_json::from_value::<TitleModelSelection>(
        json!({"providerInstance":"claude-work","model":"haiku","effort":"high","configDirectory":"/private"})
    ).is_err());
}

#[test]
fn a_receipt_an_older_build_saved_has_no_refusal_type_and_untyped_ones_keep_its_bytes() {
    let saved = r#"{"projectId":null,"commandId":"c1","accepted":false,"sessionId":"s1","turnId":null,"error":"Queued message is no longer queued"}"#;
    let mut receipt: CommandReceipt = serde_json::from_str(saved).unwrap();
    assert_eq!(receipt.refusal, None);
    assert_eq!(serde_json::to_string(&receipt).unwrap(), saved);
    receipt.refusal = Some(CommandRefusal::MessageNotQueued);
    let typed = serde_json::to_value(&receipt).unwrap();
    assert_eq!(typed["refusal"], "messageNotQueued");
    assert_eq!(
        serde_json::from_value::<CommandReceipt>(typed).unwrap(),
        receipt
    );
}
