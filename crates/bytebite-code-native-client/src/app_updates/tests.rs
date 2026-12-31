use super::*;
use serde_json::{Value, json};
use std::io::Cursor;

// Disposable signing pair and prehashed packet, using the envelope from
// tests/tooling/verify-release.test.mjs. No distribution key or package.
const KEY: &str = "RWRFbyJfsIJrPQUIoeSSiXij4PYn1/IJocrTlPMoZFiswH1613WpxH9p";
const SIGNATURE: &[u8] = b"dW50cnVzdGVkIGNvbW1lbnQ6IHRlc3QKUlVSRmJ5SmZzSUpyUFQyM255THMvb2xNdy9NY1hYcEIxVHUwejhCN2F0R2NpQk82WHJTcVpoS3A5VE9KY3JqNnZHSzBwdTlIVjJBVnoyS0txUmcvSTRTaTgxUXc0Yk4va3djPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxMjMJZmlsZTphcHAJdmVyc2lvbjoxLjIuMwpXNXJqM2NCVkViM1Q4Wk5Vb3U3RkVWb0VwVlBpMFhGNzhWdFhOVVpyem1iMWNiL3VNM2xmeVpLa2g1UjBYcHJNclY5R3NsTnpuSG10Ukt3Z2VPVW9EQT09";
const BODY: &[u8] = b"local package";

fn updates(package: Package) -> Updates {
    Updates::new(
        Version::new(1, 1, 0),
        package,
        PublicKey::from_base64(KEY).unwrap(),
    )
}

fn release(version: &str, package: Package) -> Value {
    json!({
        "tag_name": format!("v{version}"),
        "body": format!("Notes for {version}"),
        "draft": false,
        "prerelease": version.contains('-'),
        "assets": [{"name":package.name()}, {"name":package.signature()}]
    })
}

fn catalog(releases: &[Value]) -> Cursor<Vec<u8>> {
    Cursor::new(serde_json::to_vec(releases).unwrap())
}

#[test]
fn checks_choose_the_highest_complete_release_on_the_selected_channel() {
    let package = Package::WindowsX64;
    let updates = updates(package);
    let mut releases = [
        release("1.2.3", package),
        release("1.3.0-beta.10", package),
        release("1.3.0-beta.2", package),
        release("1.4.0-beta.0", package),
        release("1.4.0-alpha.1", package),
        release("1.5.0", Package::MacArm64),
        release("2.0.0", package),
        release("2.1.0", package),
        release("2.2.0+build", package),
    ];
    releases[1]["prerelease"] = json!(false);
    releases[6]["draft"] = json!(true);
    releases[7]["assets"].as_array_mut().unwrap().pop();
    let stable = updates
        .check(Channel::Stable, catalog(&releases))
        .unwrap()
        .unwrap();
    assert_eq!(stable.version, Version::new(1, 2, 3));
    let beta = updates
        .check(Channel::Beta, catalog(&releases))
        .unwrap()
        .unwrap();
    assert_eq!(beta.notes, "Notes for 1.3.0-beta.10");
    let promoted = Updates::new(beta.version, package, PublicKey::from_base64(KEY).unwrap());
    assert!(
        promoted
            .check(Channel::Stable, catalog(&releases))
            .unwrap()
            .is_none()
    );
    let stable = promoted
        .check(Channel::Beta, catalog(&[release("1.3.0", package)]))
        .unwrap()
        .unwrap();
    assert_eq!(stable.version, Version::new(1, 3, 0));
    assert_eq!(
        updates.check(Channel::Beta, &b"bad catalog"[..]),
        Err(Error::InvalidCatalog)
    );
}

#[test]
fn arch_requires_its_separate_updater_signature() {
    let package = Package::ArchX64;
    let updates = updates(package);
    let mut releases = [release("1.2.3", package)];
    releases[0]["assets"][1]["name"] = json!("ByteBite-Code-linux-x64.pkg.tar.zst.sig");
    assert_eq!(updates.check(Channel::Stable, catalog(&releases)), Ok(None));
    releases[0]["assets"][1]["name"] = json!("ByteBite-Code-linux-x64.pkg.tar.zst.updater.sig");
    assert!(
        updates
            .check(Channel::Stable, catalog(&releases))
            .unwrap()
            .is_some()
    );
}

#[test]
fn download_authenticates_the_stream_and_its_signed_version_before_exposing_bytes() {
    let package = Package::WindowsX64;
    let updates = updates(package);
    let download = |version: &str, bytes: &'static [u8]| {
        let releases = [release(version, package)];
        let offer = updates
            .check(Channel::Stable, catalog(&releases))
            .unwrap()
            .unwrap();
        updates.download(
            &offer,
            catalog(&releases),
            |requested, name| {
                assert_eq!(requested, &offer.version);
                Ok(match name {
                    "ByteBite-Code-windows-x64-setup.exe.sig" => SIGNATURE,
                    "ByteBite-Code-windows-x64-setup.exe" => bytes,
                    _ => panic!("unexpected asset"),
                })
            },
            &AtomicBool::new(false),
        )
    };
    let mut verified = download("1.2.3", BODY).unwrap();
    let mut body = Vec::new();
    verified.read_to_end(&mut body).unwrap();
    assert_eq!(body, BODY);
    assert_eq!(download("1.2.4", BODY).unwrap_err(), Error::SignedVersion);
    assert_eq!(download("1.2.3", b"changed").unwrap_err(), Error::Signature);
}

#[test]
fn changed_offer_cancellation_and_read_errors_never_produce_a_package() {
    let package = Package::WindowsX64;
    let updates = updates(package);
    let releases = [release("1.2.3", package)];
    let offer = updates
        .check(Channel::Stable, catalog(&releases))
        .unwrap()
        .unwrap();
    let cancel = AtomicBool::new(false);
    let result = updates.download(
        &offer,
        catalog(&[]),
        |_, _| -> io::Result<&'static [u8]> { panic!("stale offer must not fetch assets") },
        &cancel,
    );
    assert_eq!(result.unwrap_err(), Error::ReleaseChanged);
    let result = updates.download(
        &offer,
        catalog(&releases),
        |_, name| {
            if name.ends_with(".sig") {
                Ok(SIGNATURE)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
        },
        &cancel,
    );
    assert_eq!(result.unwrap_err(), Error::Transfer);
    let result = updates.download(
        &offer,
        catalog(&releases),
        |_, name| {
            if name.ends_with(".sig") {
                return Ok(SIGNATURE);
            }
            cancel.store(true, Ordering::Relaxed);
            Ok(BODY)
        },
        &cancel,
    );
    assert_eq!(result.unwrap_err(), Error::Cancelled);
    let result = updates.download(
        &offer,
        catalog(&releases),
        |_, _| Ok(io::repeat(0)),
        &AtomicBool::new(false),
    );
    assert_eq!(result.unwrap_err(), Error::TooLarge);
}

#[test]
fn an_unbounded_stream_stops_at_the_byte_limit_or_the_next_cancelled_chunk() {
    let cancelled = AtomicBool::new(false);
    let mut written = 0;
    let result = stream_package(io::repeat(0), 32768, &cancelled, |chunk| {
        written += chunk.len();
        Ok(())
    });
    assert_eq!(result, Err(Error::TooLarge));
    assert_eq!(written, 32768);
    let result = stream_package(io::repeat(0), 65536, &cancelled, |_| {
        cancelled.store(true, Ordering::Relaxed);
        Ok(())
    });
    assert_eq!(result, Err(Error::Cancelled));
}

#[test]
fn release_notes_omit_installation_sections_but_keep_fenced_examples() {
    assert_eq!(update_notes("\u{feff}Welcome\u{85}"), "Welcome\u{85}");
    assert_eq!(
        update_notes("~~~\nExample\n~~~\u{feff}\n## Install or update\nhidden"),
        "~~~\nExample\n~~~"
    );
    let body = "  Welcome\r\n~~~txt\r\n## Install or update\r\n~~~~\r\nDone.\r\n  ### INSTALL OR UPDATE ##\r\nhidden";
    assert_eq!(
        update_notes(body),
        "Welcome\r\n~~~txt\r\n## Install or update\r\n~~~~\r\nDone."
    );
    assert_eq!(
        update_notes("## Install or update#"),
        "## Install or update#"
    );
}

#[test]
fn reopening_the_same_profile_does_not_repeat_an_upgrade_or_overwrite_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let check = |version| {
        let Some(notice) = upgrade_notice(dir.path(), version, false)? else {
            return Ok(false);
        };
        let show = notice.show;
        notice.window_ready()?;
        Ok(show)
    };
    assert_eq!(check("1.0.0"), Ok(false));
    // The profile opened but the window failed. Leave this upgrade pending.
    drop(upgrade_notice(dir.path(), "1.1.0", false).unwrap());
    assert_eq!(check("1.1.0"), Ok(true));
    assert_eq!(check("1.0.0"), Ok(false));
    assert_eq!(check("1.1.0"), Ok(false));
    let marker = dir.path().join("installed-version");
    std::fs::write(&marker, "broken").unwrap();
    assert_eq!(check("1.2.0"), Err(Error::Storage));
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "broken");
}

#[test]
fn installed_notes_are_offered_once_per_upgrade_including_legacy_migration() {
    let beta = Version::parse("1.2.3-beta.10").unwrap();
    let stable = Version::new(1, 2, 3);
    let mut highest = None;
    assert!(!record_upgrade(&mut highest, &beta, false));
    assert!(record_upgrade(&mut highest, &stable, false));
    assert!(!record_upgrade(&mut highest, &beta, false));
    assert!(!record_upgrade(&mut highest, &stable, false));
    let mut legacy = None;
    assert!(record_upgrade(&mut legacy, &stable, true));
    assert!(!record_upgrade(&mut legacy, &stable, true));
}

fn desktop_updates() -> AppUpdates {
    use std::sync::Arc;
    let mut app = AppUpdates::private(None, None);
    app.distribution = Some(Arc::new(session::Distribution {
        releases: updates(Package::WindowsX64),
        catalog: || Ok(Box::new(catalog(&[release("1.2.3", Package::WindowsX64)]))),
        asset: |_, name| {
            Ok(Box::new(if name.ends_with(".sig") {
                SIGNATURE
            } else {
                BODY
            }))
        },
        install: |mut package| {
            let mut bytes = Vec::new();
            package.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, BODY);
            Err("installer declined".into())
        },
    }));
    app
}

fn offer(app: &mut AppUpdates) -> std::sync::Arc<Offer> {
    let check = app.check().unwrap();
    assert!(app.check().is_none());
    assert!(matches!(app.finish(check.run()), Step::Done));
    let Phase::Available(shown) = app.phase() else {
        panic!("missing offer")
    };
    shown.clone()
}

#[test]
fn only_the_confirmed_offer_can_start_one_download_and_a_late_channel_change_cancels_it() {
    let mut app = AppUpdates::private(None, None);
    assert!(app.check().is_none());
    assert!(matches!(app.phase(), Phase::Failed(_)));
    let mut app = desktop_updates();
    let stale = offer(&mut app);
    let current = offer(&mut app);
    assert!(app.download(&stale, false).is_none());
    assert!(app.download(&current, true).is_none());
    let download = app.download(&current, false).unwrap();
    assert!(app.download(&current, false).is_none());
    let result = download.run();
    assert!(app.observe(Some(Channel::Beta)).is_none());
    assert!(app.observe(Some(Channel::Stable)).is_none());
    let Step::Recheck(fresh) = app.finish(result) else {
        panic!("accepted superseded package")
    };
    assert!(matches!(app.finish(fresh.run()), Step::Done));
    assert!(matches!(app.phase(), Phase::Available(_)));
}

#[test]
fn refused_restart_leaves_checks_usable_and_failed_shutdown_cannot_reach_the_installer() {
    let mut app = desktop_updates();
    let ready = |app: &mut AppUpdates| {
        let current = offer(app);
        let download = app.download(&current, false).unwrap();
        let Step::Restart(intent) = app.finish(download.run()) else {
            panic!("missing verified package")
        };
        intent
    };
    drop(ready(&mut app));
    app.restart_refused();
    assert!(matches!(app.phase(), Phase::Failed(_)));
    for (clean, released) in [(false, false), (true, false), (true, true)] {
        let intent = ready(&mut desktop_updates());
        let result = intent.handoff(clean, || {
            assert!(clean);
            released
        });
        assert_eq!(
            result.unwrap_err() == "installer declined",
            clean && released
        );
    }
    let _ = ready(&mut app);
}

#[cfg(feature = "acceptance")]
#[tokio::test]
async fn a_verified_restart_releases_both_profile_locks_even_when_the_installer_declines() {
    use crate::host::Host;
    let root = tempfile::tempdir().unwrap();
    let host = Host::isolated(&root).unwrap();
    let mut updates = desktop_updates();
    let shown = offer(&mut updates);
    let downloading = updates.download(&shown, false).unwrap();
    let Step::Restart(intent) = updates.finish(downloading.run()) else {
        panic!("expected a verified package")
    };
    let reserved = host.reserve_restart(intent).unwrap();
    assert!(Host::isolated(&root).is_err(), "released before shutdown");
    assert_eq!(reserved.finish().await.unwrap_err(), "installer declined");
    // Keep the old Host alive, as the desktop and its quit hook do.
    let reopened = Host::isolated(&root).unwrap();
    assert!(host.shutdown().await);
    assert!(reopened.shutdown().await);
}
