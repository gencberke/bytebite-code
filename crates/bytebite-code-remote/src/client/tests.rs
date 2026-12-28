use super::*;
use crate::directory::Membership;
use bytebite_code_contracts::{RemoteDirectoryDevice, RemoteDirectorySnapshot, RemoteRole};
use iroh::SecretKey;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

// Drive a real Sync but hold its reply until SignOut has cleared the routes.
// Neither the OS credential store nor an external gateway is involved.
#[tokio::test]
async fn sign_out_invalidates_an_in_flight_directory_reply() {
    sign_out_during_status(false).await;
}

#[tokio::test]
async fn sign_out_invalidates_an_already_synced_status_waiting_for_the_line() {
    sign_out_during_status(true).await;
}

async fn sign_out_during_status(after_sync: bool) {
    let root = tempfile::tempdir().unwrap();
    let client = RemoteClient::new(root.path());
    let gateway = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let directory = Directory::test_gateway(gateway.local_addr().unwrap());
    let key = SecretKey::generate();
    let profile = Profile::new(
        &directory,
        &key,
        "a".repeat(64),
        "Client".into(),
        "user".into(),
    )
    .unwrap();
    let snapshot = RemoteDirectorySnapshot {
        username: profile.username.clone(),
        account_id: profile.account_id.clone(),
        version: 1,
        theme: "system".into(),
        language: "en".into(),
        devices: vec![RemoteDirectoryDevice {
            role: RemoteRole::Client,
            endpoint_id: profile.client_id.clone(),
            label: profile.label.clone(),
            online: true,
            suspended: false,
            last_seen_ms: now_ms(),
            device_id: None,
            kind: None,
        }],
        pending: vec![],
        bindings: vec![],
        lease_until_ms: now_ms() + 60_000,
    };
    let response = serde_json::to_string(&Reply::Snapshot {
        snapshot: snapshot.clone(),
    })
    .unwrap();
    {
        let mut state = client.0.control.lock().await;
        state.profile = Some(profile);
        state.account = Some(Account {
            directory,
            key,
            member: Membership {
                token: Zeroizing::new("local".into()),
                snapshot,
            },
        });
    }
    timeout(Duration::from_secs(10), async {
        let status = client.action(Action::Status);
        tokio::pin!(status);
        let mut stream = tokio::select! {
            result = &mut status => panic!("status settled before Sync: {}", result.is_ok()),
            pair = gateway.accept() => pair.unwrap().0,
        };
        let mut data = [0u8; 4096];
        tokio::select! {
            result = &mut status => panic!("status settled before request: {}", result.is_ok()),
            count = stream.read(&mut data) => assert!(count.unwrap() > 0),
        }
        let line = client.0.line.lock().await;
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{response}",
                    response.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        if after_sync {
            // Drive Status as far as the blocked line, without relying on
            // wall-clock guesses about when the HTTP client read the reply.
            std::future::poll_fn(|cx| {
                assert!(status.as_mut().poll(cx).is_pending());
                if client.routes().unwrap().leased() {
                    std::task::Poll::Ready(())
                } else {
                    std::task::Poll::Pending
                }
            })
            .await;
        }
        let sign_out = client.action(Action::SignOut);
        tokio::pin!(sign_out);
        tokio::select! {
            biased;
            _ = &mut sign_out => panic!("status still owns the account"),
            _ = std::future::ready(()) => {}
        }
        drop(line);
        let Outcome::Status { status } = status.await.unwrap() else {
            panic!("expected status")
        };
        assert!(!status.available, "late Sync revived a signed-out account");
        assert!(status.snapshot.is_none() && status.connections.is_empty());
        assert_eq!(status.message.as_deref(), Some(CHANGED));
        assert!(!client.routes().unwrap().leased());
    })
    .await
    .expect("the isolated gateway did not finish");
}

// Both callers are waiting behind the same read. Dropping either request
// must not re-enable the old account while another revocation is active.
#[tokio::test]
async fn cancelling_one_sign_out_does_not_cancel_another() {
    let root = tempfile::tempdir().unwrap();
    let client = RemoteClient::new(root.path());
    let lock = client.0.control.lock().await;
    let mut first = Box::pin(client.action(Action::SignOut));
    let mut second = Box::pin(client.action(Action::SignOut));
    std::future::poll_fn(|cx| {
        assert!(first.as_mut().poll(cx).is_pending());
        assert!(second.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    drop(first);
    drop(lock);
    assert!(
        timeout(Duration::from_secs(1), client.action(Action::Status))
            .await
            .expect("a second caller is still revoking access")
            .is_err()
    );
    drop(second);
    assert!(matches!(
        client.action(Action::Status).await,
        Ok(Outcome::Status { .. })
    ));
}
