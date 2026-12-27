//! Real engine and typed provider input. The connection owns partial files;
//! the durable intent and the committed message outlive that connection.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteMessageFile,
    RemoteSendStatus as Status,
};
use bytebite_code_engine::RemoteOwner;
use sha2::{Digest, Sha256};

const BLOCK: usize = 128 * 1024;

fn block(f: &Fixture, id: &str, offset: usize, bytes: &[u8]) -> Call {
    Call::MessageBlock {
        session_id: f.session.clone(),
        intent_id: id.into(),
        index: 0,
        offset: offset as u32,
        data_base64: STANDARD.encode(bytes),
    }
}

fn file(bytes: &[u8]) -> RemoteMessageFile {
    RemoteMessageFile {
        name: "from-phone.txt".into(),
        size_bytes: bytes.len() as u32,
        sha256: format!("{:x}", Sha256::digest(bytes)),
    }
}

async fn upload(f: &Fixture, link: &RemoteOwner, intent: &str, bytes: &[u8]) {
    for (index, chunk) in bytes.chunks(BLOCK).enumerate() {
        let call = block(f, intent, index * BLOCK, chunk);
        assert!(call.requires_session_controls());
        let reply = f
            .engine
            .remote_owner_call_if(link, call, |_| true)
            .await
            .unwrap();
        assert!(
            matches!(reply, Reply::MessageBlock {received} if received as usize == index * BLOCK + chunk.len())
        );
    }
}

async fn message(f: &Fixture, intent: &str, text: &str, bytes: &[u8], queue: bool) -> Call {
    let catalog = read_catalog(&f.engine, &f.session).await;
    assert_eq!(catalog.supports_attachments, Some(true));
    Call::Send {
        session_id: f.session.clone(),
        intent_id: intent.into(),
        revision: catalog.revision,
        text: text.into(),
        queue,
        files: Some(vec![file(bytes)]),
    }
}

async fn submit(f: &Fixture, link: &RemoteOwner, call: Call) -> (Status, Option<String>) {
    assert!(call.requires_session_controls());
    let Reply::Receipt {
        status, session_id, ..
    } = f
        .engine
        .remote_owner_call_if(link, call, |_| true)
        .await
        .unwrap()
    else {
        panic!("missing receipt")
    };
    (status, session_id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn attachments_bind_the_first_followup_and_queued_message_to_their_own_intent() {
    let f = fixture().await;
    let phone = RemoteOwner::new(PHONE.into());
    let bytes = vec![b'x'; BLOCK + 3];
    upload(&f, &phone, "new", &bytes).await;
    let first = Call::Start {
        harness_revision: None,
        session_id: f.session.clone(),
        intent_id: "new".into(),
        revision: read_catalog(&f.engine, &f.session).await.revision,
        text: "Describe the file".into(),
        files: Some(vec![file(&bytes)]),
        selection: Some(pick("Test provider", "model-b", None)),
    };
    let (status, created) = submit(&f, &phone, first.clone()).await;
    assert!(matches!(status, Status::Admitted));
    let created = created.unwrap();
    let reconnect = RemoteOwner::new(PHONE.into());
    assert_eq!(
        submit(&f, &reconnect, first.clone()).await.1.as_deref(),
        Some(created.as_str())
    );
    let mut changed = first;
    if let Call::Start {
        files: Some(files), ..
    } = &mut changed
    {
        files[0].name = "different.txt".into();
    }
    assert!(matches!(
        submit(&f, &phone, changed).await.0,
        Status::Conflict
    ));
    wait(|| f.provider.files.lock().unwrap().len() == 1).await;
    assert_eq!(f.provider.files.lock().unwrap()[0].1, bytes);
    let page = f.engine.session_attachments(&created, 0).unwrap();
    assert_eq!(page.total, 1);
    let (item, saved) = &page.entries[0];
    assert_eq!(saved.size_bytes as usize, bytes.len());
    assert!(
        f.engine
            .read_message_attachment(&created, item, &saved.id)
            .is_ok()
    );
    assert!(
        f.engine
            .read_message_attachment(&f.session, item, &saved.id)
            .is_err()
    );
    assert_eq!(
        f.engine.session_attachments(&f.session, 0).unwrap().total,
        0
    );
    assert!(!f.workspace.join(&saved.name).exists());

    upload(&f, &phone, "follow", b"working").await;
    let follow = message(&f, "follow", "Wait for the queue", b"working", false).await;
    assert!(matches!(
        submit(&f, &phone, follow).await.0,
        Status::Admitted
    ));
    wait(|| f.provider.files.lock().unwrap().len() == 2).await;
    upload(&f, &phone, "queued", b"next file").await;
    let next = message(&f, "queued", "", b"next file", true).await;
    assert!(matches!(
        submit(&f, &phone, next.clone()).await.0,
        Status::Queued
    ));
    assert!(matches!(submit(&f, &phone, next).await.0, Status::Queued));
    let entries = f
        .engine
        .read_session_control(&f.session)
        .unwrap()
        .summary
        .queue
        .entries;
    assert_eq!(entries.len(), 1);
    let queued = entries[0].attachments.as_ref().unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(
        f.engine
            .read_queued_attachment(&f.session, &entries[0].id, &queued[0].id)
            .unwrap()
            .text_preview
            .as_deref(),
        Some("next file")
    );
    let view = f
        .engine
        .remote_owner_call_if(
            &phone,
            Call::SessionChanges {
                session_id: f.session.clone(),
                epoch: String::new(),
                after: None,
            },
            |_| true,
        )
        .await
        .unwrap();
    assert!(
        !serde_json::to_string(&view)
            .unwrap()
            .contains("from-phone.txt")
    );
    let Reply::SessionView {
        control,
        editable_queue_ids,
        ..
    } = view
    else {
        panic!("missing queue")
    };
    assert_eq!(control.summary.queue.entries[0].text, "Attachments");
    assert_eq!(editable_queue_ids, Some(vec![]));
    f.provider.release.notify_one();
    wait(|| f.provider.files.lock().unwrap().len() == 3).await;
    assert_eq!(f.provider.files.lock().unwrap()[2].1, b"next file");
    assert_eq!(
        f.engine.session_attachments(&f.session, 0).unwrap().total,
        2
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_changed_and_cross_connection_attachments_cannot_admit_work() {
    let f = fixture().await;
    let phone = RemoteOwner::new(PHONE.into());
    let bytes = b"original";
    assert!(
        f.engine
            .remote_owner_call_if(&phone, block(&f, "skip", BLOCK, bytes), |_| true)
            .await
            .is_err()
    );
    assert!(
        f.engine
            .remote_owner_call_if(&phone, block(&f, "denied", 0, bytes), |_| false)
            .await
            .is_err()
    );
    for id in ["denied", "cross", "changed", "missing", "stale", "unsafe"] {
        if id != "denied" && id != "missing" {
            upload(&f, &phone, id, bytes).await;
        }
        let mut call = message(&f, id, "Keep me unsent", bytes, false).await;
        if let Call::Send {
            files: Some(files),
            revision,
            ..
        } = &mut call
        {
            match id {
                "changed" => files[0] = file(b"tampered"),
                "stale" => *revision = "previous".into(),
                "unsafe" => files[0].name = "../unsafe".into(),
                _ => {}
            }
        }
        let other = RemoteOwner::new(PHONE.into());
        let link = if id == "cross" { &other } else { &phone };
        assert!(
            matches!(submit(&f, link, call.clone()).await.0, Status::Refused),
            "{id}"
        );
        assert!(matches!(submit(&f, &phone, call).await.0, Status::Refused));
        assert!(
            f.engine
                .remote_owner_call_if(&phone, block(&f, id, 0, bytes), |_| true)
                .await
                .is_err()
        );
    }
    assert!(f.provider.files.lock().unwrap().is_empty());
    assert_eq!(
        f.engine.session_attachments(&f.session, 0).unwrap().total,
        0
    );
}
