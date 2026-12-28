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
