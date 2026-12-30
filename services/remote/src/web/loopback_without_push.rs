use super::*;
use bytebite_code_contracts::RemoteProofPurpose;

#[tokio::test]
async fn rejects_push_configuration_before_opening_a_store() {
    let root = tempfile::tempdir().unwrap();
    let options = Options::parse_from([
        "directory",
        "--origin",
        "http://127.0.0.1:8080",
        "--allow-loopback-http",
        "--web-root",
        ".",
        "--data-dir",
        root.path().to_str().unwrap(),
        "--push-contact",
        "mailto:test@example.com",
    ]);
    assert!(
        serve(options)
            .await
            .unwrap_err()
            .to_string()
            .contains("--push-contact")
    );
    assert_eq!(root.path().read_dir().unwrap().count(), 0);
}

#[test]
fn never_opens_an_unmarked_profile_even_without_push() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("private");
    let origin = "http://127.0.0.1:8080";
    drop(Directory::open(&data, origin).unwrap());
    drop(Directory::open(&data, origin).unwrap());
    std::fs::remove_file(data.join(".loopback-http")).unwrap();
    std::fs::remove_file(data.join("directory.lock")).unwrap();
    let db = data.join("directory.sqlite3");
    let before = std::fs::read(&db).unwrap();
    let Err(error) = Directory::open(&data, origin) else {
        panic!("accepted an existing profile without a loopback marker");
    };
    assert!(error.to_string().contains("empty directory"));
    assert!(!data.join("directory.lock").exists());
    assert_eq!(std::fs::read(db).unwrap(), before);
}

#[test]
fn refuses_an_existing_push_store() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("private");
    let origin = "http://127.0.0.1:8080";
    let directory = Directory::open(&data, origin).unwrap();
    directory
        .lock()
        .unwrap()
        .execute("INSERT INTO vapid VALUES(1,'test')", [])
        .unwrap();
    drop(directory);
    let Err(error) = Directory::open(&data, origin) else {
        panic!("accepted a push store")
    };
    assert!(error.to_string().contains("requires the web-push feature"));
}

#[tokio::test]
async fn http_enrollment_requires_proof_and_exposes_no_push_capability() {
    let root = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let directory = Directory::open(&root.path().join("private"), &origin).unwrap();
    let app = router(
        directory,
        root.path().join("web"),
        Arc::new(relay::Rooms::new(None)),
        false,
    )
    .unwrap();
    let server = tokio::spawn(ingress::accept(listener, app));
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap();
    let url = format!("{origin}/api/v2");
    let wrong_origin = client
        .post(&url)
        .header("Origin", "https://other.test")
        .send()
        .await
        .unwrap();
    assert_eq!(wrong_origin.status(), StatusCode::FORBIDDEN);
    let call = async |token: &str, request: Call| {
        let mut post = client
            .post(&url)
            .header("Origin", &origin)
            .header("Content-Type", "application/json")
            .body(serde_json::to_vec(&request).unwrap());
        if !token.is_empty() {
            post = post.bearer_auth(token);
        }
        let response = post.send().await.unwrap().error_for_status().unwrap();
        assert_eq!(response.headers()["cache-control"], "no-store");
        serde_json::from_slice::<Reply>(&response.bytes().await.unwrap()).unwrap()
    };
    assert!(matches!(
        call("", Call::PushKey).await,
        Reply::Error {
            code: Error::Unauthorized
        }
    ));
    let Reply::Account {
        account_id, token, ..
    } = call(
        "",
        Call::Register {
            username: "loopback".into(),
            password: "synthetic test password".into(),
        },
    )
    .await
    else {
        panic!("registration failed")
    };
    assert!(matches!(
        call(&token, Call::Sync).await,
        Reply::Error {
            code: Error::Forbidden
        }
    ));
    let key = iroh::SecretKey::generate();
    let Reply::Challenge { challenge } = call(
        &token,
        Call::Challenge {
            account_id,
            endpoint_id: key.public().to_string(),
            role: Role::Client,
            purpose: RemoteProofPurpose::Enroll,
        },
    )
    .await
    else {
        panic!("challenge failed")
    };
    let proof = Call::Prove {
        signature: hex::encode(key.sign(challenge.as_bytes()).to_bytes()),
        challenge,
        label: "Loopback client".into(),
        device_kind: None,
    };
    let Reply::Session { token, .. } = call(&token, proof).await else {
        panic!("proof failed")
    };
    assert!(matches!(
        call(&token, Call::PushKey).await,
        Reply::PushKey { public_key: None }
    ));
    for request in [
        Call::Unsubscribe,
        Call::Subscribe {
            endpoint: String::new(),
            p256dh: String::new(),
            auth: String::new(),
        },
    ] {
        assert!(matches!(
            call(&token, request).await,
            Reply::Error {
                code: Error::Unavailable
            }
        ));
    }
    assert!(matches!(
        call(&token, Call::Sync).await,
        Reply::Snapshot { .. }
    ));
    server.abort();
    let _ = server.await;
}
