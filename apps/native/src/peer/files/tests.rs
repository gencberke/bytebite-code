use super::{Files, Palette, PeerView, Remote, Retained, Route, Upload, protocol, retention};
use gpui::{AppContext, Context};

#[gpui::test]
fn navigating_away_cannot_drop_a_remote_write(cx: &mut gpui::TestAppContext) {
    Remote::with_local_account(|remote| {
        cx.update(|cx| {
            let peer = retention::tests::connected_peer(
                "account",
                "host",
                "grant",
                &["read", "fileWrite"],
            );
            let palette = Palette::new(false, false);
            let view = cx.new(|cx| {
                let mut view = PeerView::new(
                    remote.clone(),
                    peer.clone(),
                    "Remote".into(),
                    palette,
                    Retained::default(),
                    Default::default(),
                    cx,
                );
                // Keep the operation queued on the UI thread without dialing a host.
                view.lease = None;
                view
            });
            let route = Route {
                remote,
                peer,
                session: "session".into(),
                epoch: "epoch".into(),
                workspace: "/test".into(),
            };
            let panel = cx.new(|cx| Files::new(route.clone(), palette, cx));
            view.update(cx, |view, cx| {
                view.files = Some(panel.clone());
                assert!(view.can_close(cx));
                let begin = |files: &mut Files, cx: &mut Context<Files>| {
                    files.cancel(cx); // Release the initial directory read.
                    let upload = Upload {
                        bytes: vec![],
                        digest: protocol::digest(&[]),
                        version: None,
                    };
                    files.begin("empty".into(), Some(upload), false, cx);
                };
                panel.update(cx, begin);
                view.toggle_files(cx);
                assert!(view.files.is_some());
                assert!(view.can_hide());
                assert!(!view.can_close(cx));
                panel.update(cx, |files, cx| files.cancel(cx));
                assert!(view.can_close(cx));

                panel.update(cx, begin);
                panel.update(cx, |files, cx| {
                    files.publish(cx).unwrap();
                    files.cancel(cx);
                });
                assert!(!view.can_close(cx));
                view.clear_reader(cx);
                assert!(view.upload_unconfirmed);
                assert!(view.can_close(cx));

                // Lost reply first, then disconnect before the next UI update.
                view.upload_unconfirmed = false;
                let panel = cx.new(|cx| Files::new(route, palette, cx));
                view.files = Some(panel.clone());
                panel.update(cx, begin);
                panel.update(cx, |files, cx| {
                    files.publish(cx).unwrap();
                    files.finish_transfer(Err("Lost reply".into()), cx);
                    assert!(files.notice.is_none());
                });
                assert!(view.can_close(cx));
                view.clear_reader(cx);
                assert!(view.upload_unconfirmed);
                assert!(view.can_close(cx));
            });
        });
        // Dropping a GPUI task schedules its future (and the account it owns)
        // for destruction on the executor. Drain it before closing the store.
        cx.run_until_parked();
    });
}

#[gpui::test]
fn hidden_paused_transfers_wait_for_the_original_session_and_user(cx: &mut gpui::TestAppContext) {
    use super::{SessionView, Transfer, View};
    use serde_json::{from_value, json};

    Remote::with_local_account(|remote| {
        cx.update(|cx| {
            let peer = retention::tests::connected_peer(
                "account", "host", "grant", &["read", "fileRead", "fileWrite"],
            );
            let palette = Palette::new(false, false);
            let route = Route {
                remote: remote.clone(),
                peer: peer.clone(),
                session: "session".into(),
                epoch: "epoch".into(),
                workspace: "/test".into(),
            };
            for writing in [false, true] {
                let view = cx.new(|cx| PeerView::new(
                    remote.clone(), peer.clone(), "Remote".into(), palette, Retained::default(), Default::default(), cx,
                ));
                view.update(cx, |view, cx| {
                    let restore_session = |view: &mut PeerView| {
                        view.disconnected = false;
                        view.selected = Some("session".into());
                        view.snapshot = Some(from_value(json!({
                            "epoch":"epoch","sequence":10,"providerUpdates":{"checksEnabled":false,"entries":[]},
                            "projects":[],"sessions":[]
                        })).unwrap());
                        view.session = Some(SessionView {
                            activity: "test-activity".into(),
                            control: from_value(json!({
                                "epoch":"epoch","sequence":10,"sessionId":"session","runtimePresent":true,
                                "summary":{
                                    "id":"session","title":"Session","workspace":"/test","provider":"test","providerInstance":"test",
                                    "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"working",
                                    "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
                                },
                                "pendingRequests":[]
                            })).unwrap(),
                            revision: "revision".into(),
                            template: None,
                            editable: None,
                            catalogs: Default::default(),
                        });
                    };
                    restore_session(view);
                    let panel = cx.new(|_| Files::idle(route.clone(), palette, View::Paused(Transfer::paused(route.clone(), writing))));
                    view.show_files(panel.clone(), cx);
                    view.watch = Some(cx.spawn(async |_, _| std::future::pending().await));
                    view.set_window_visible(false, cx);
                    assert!(view.reader_paused && view.watch.is_none() && view.lease.is_none());
                    assert_eq!(view.upload_at_risk(cx), writing);
                    assert_eq!(view.can_close(cx), !writing);
                    view.set_window_visible(true, cx);
                    assert!(view.reader_paused && view.lease.is_some());

                    assert!(view.has_paused_transfer(cx));
                    // Resume must not take the bytes from the panel until the
                    // host confirms both the destination and the offset.
                    panel.update(cx, |files, cx| files.resume(cx));
                    assert!(view.has_paused_transfer(cx));
                    assert!(panel.read(cx).needs_connection());
                    // No queued task runs before this update ends. Simulate a
                    // transient failed renewal followed by a failed retry.
                    view.disconnect(cx);
                    view.disconnect(cx);
                    assert!(view.files.is_none() && panel.read(cx).closed);
                    assert_eq!(view.upload_at_risk(cx), writing);
                    restore_session(view);
                    view.sync_files(false, cx);
                    let restored = view.files.as_ref().unwrap().read(cx);
                    assert!(!restored.needs_connection());
                    assert!(matches!(&restored.view, View::Paused(t)
                        if t.path == "file.txt" && t.offset == 4 && t.upload() == writing));

                    view.disconnect(cx);
                    if writing {
                        view.stop_reconnecting(cx);
                        assert!(view.lease.is_none());
                    }
                    restore_session(view);
                    if !writing {
                        view.session.as_mut().unwrap().control.summary.workspace = "/other".into();
                    }
                    view.sync_files(false, cx);
                    assert!(view.files.is_none() && view.can_close(cx));
                    if !writing {
                        assert!(view.notice.as_deref().unwrap().contains("paused transfer"));
                    }
                    restore_session(view);
                    view.sync_files(false, cx);
                    assert!(view.files.is_none());
                    view.lease = None;
                    if writing {
                        let panel = cx.new(|_| Files::idle(route.clone(), palette, View::Paused(Transfer::paused(route.clone(), true))));
                        view.show_files(panel, cx);
                        view.reader_paused = true;
                        assert!(!view.can_close(cx));
                        view.close_files(cx);
                        assert!(view.can_close(cx) && !view.has_paused_transfer(cx));
                    }
                });
            }
        });
        cx.run_until_parked();
    });
}
