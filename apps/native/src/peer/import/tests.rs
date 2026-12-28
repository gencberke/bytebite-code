use super::{Call, Choice, DraftKey, ExternalSessions, Reply, Source, Target, preview};
use crate::peer::retention::tests::connected_peer;
use bytebite_code_contracts::ExternalSession;

const SCOPES: &[&str] = &["read", "operate", "import"];

fn target() -> Target {
    Target {
        key: DraftKey {
            peer: connected_peer("account", "host", "grant", SCOPES),
            starting: true,
            ..DraftKey::test_key()
        },
        visit: "visit".into(),
        revision: "template".into(),
        selection: None,
        project: "project".into(),
        folder: "folder".into(),
        provider: "Claude".into(),
        source: Source {
            instance: "Claude".into(),
            label: "Claude Code".into(),
            revision: None,
        },
    }
}

#[test]
fn an_import_only_uses_the_reviewed_host_template_and_profile() {
    let mut t = target();
    let mut choice = Choice {
        instance: "Claude".into(),
        revision: "file.generation".into(),
    };
    assert!(matches!(t.call(None), Some(Call::ImportPreview { .. })));
    assert!(
        matches!(t.call(Some(choice.clone())), Some(Call::ImportSession { session_id, revision, source_revision })
        if session_id == t.key.session && revision == "template" && source_revision == "file.generation")
    );
    choice.instance = "other".into();
    assert!(t.call(Some(choice.clone())).is_none());
    choice.instance = "Claude".into();
    t.key.starting = false;
    assert!(t.call(None).is_none());
    t.key.starting = true;
    t.key.peer = connected_peer("account", "host", "grant", &["read", "operate"]);
    assert!(t.call(None).is_none());
    assert!(t.call(Some(choice)).is_none());
}

#[test]
fn a_late_receipt_cannot_redirect_a_new_visit_or_another_grant() {
    let reviewed = target();
    let accept = |t: &Target, id: &str| {
        reviewed.receipt(
            Some(t),
            Some(Reply::Imported {
                session_id: id.into(),
            }),
        )
    };
    assert_eq!(accept(&reviewed, "new").as_deref(), Some("new"));
    assert!(accept(&reviewed, &reviewed.key.session).is_none());
    assert!(
        reviewed
            .receipt(
                None,
                Some(Reply::Imported {
                    session_id: "new".into()
                })
            )
            .is_none()
    );
    for change in [
        (|t: &mut Target| t.key.epoch = "replaced".into()) as fn(&mut Target),
        |t| t.key.peer = connected_peer("account", "other", "grant", SCOPES),
        |t| t.key.peer = connected_peer("account", "host", "renewed", SCOPES),
        |t| t.project = "other".into(),
        |t| t.revision = "new-template".into(),
        |t| t.visit = "new".into(),
    ] {
        let mut current = reviewed.clone();
        change(&mut current);
        assert!(accept(&current, "new").is_none());
    }
}

#[test]
fn ambiguous_or_unredacted_history_is_not_selectable() {
    let entry = ExternalSession {
        conversation_id: "opaque".into(),
        revision: "opaque".into(),
        title: "Review".into(),
        modified_ms: 1,
        messages: 1,
        omitted: 0,
        resumable: true,
    };
    let read = |entries| {
        preview(Some(Reply::ImportPreview {
            sessions: ExternalSessions {
                entries,
                partial: true,
                ..Default::default()
            },
        }))
    };
    assert!(read(vec![entry.clone()]).unwrap().partial);
    assert!(read(vec![entry.clone(), entry.clone()]).is_err());
    assert!(
        read(vec![ExternalSession {
            conversation_id: "provider-id".into(),
            ..entry
        }])
        .is_err()
    );
}
