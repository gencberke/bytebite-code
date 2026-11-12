#[tokio::test(flavor = "current_thread")]
async fn capture_foundation_v1_fixtures() {
    let output = PathBuf::from(std::env::var("SPHYRNA_V1_CAPTURE").unwrap());
    std::fs::create_dir_all(&output).unwrap();
    for name in ["completed", "pending"] {
        let h = Harness::new("approval");
        h.start().await;
        let s = h.wait(|s| s.sessions.first().is_some_and(|s| !s.requests.is_empty())).await;
        if name == "completed" {
            let r = &s.sessions[0].requests[0];
            assert!(h.answer("fixture-approval", &r.id, &r.options[0].id).accepted);
            h.gate("resolution");
            h.wait(|s| s.sessions[0].turns[0].status == TurnStatus::Completed).await;
        }
        std::fs::copy(h.dir.path().join("store/history.sqlite3"), output.join(format!("{name}.sqlite3"))).unwrap();
        std::fs::write(output.join(format!("{name}-snapshot.json")), serde_json::to_vec_pretty(&h.engine.snapshot()).unwrap()).unwrap();
        h.engine.shutdown().await;
    }
}
