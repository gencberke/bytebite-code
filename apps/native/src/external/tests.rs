use super::*;

fn source(instance: &str) -> Source {
    Source {
        instance: instance.into(),
        label: instance.into(),
        revision: None,
    }
}
fn scan(modified: i64) -> Result<ExternalSessions, String> {
    Ok(ExternalSessions {
        entries: vec![ExternalSession {
            conversation_id: "thread".into(),
            title: "Same title".into(),
            modified_ms: modified,
            messages: 200,
            omitted: 19,
            revision: "revision".into(),
            resumable: false,
        }],
        skipped: 2,
        duplicates: 1,
        partial: true,
    })
}

#[test]
fn later_profiles_cannot_redirect_a_selected_conversation() {
    let mut view = Review::default();
    let a = source("a");
    view.append(&a, scan(1));
    let choice = view.items[0].choice.clone();
    assert_eq!(view.apply(Action::Confirm(choice.clone()), true), None);
    view.apply(Action::Choose(choice.clone()), true);
    view.append(&source("b"), scan(2));
    assert_eq!(view.items[0].choice.instance, "b");
    assert_eq!(view.selected().unwrap().source, "a");
    assert!(view.notices.iter().any(|n| n.contains("already imported")));
    assert!(view.notices.iter().any(|n| n.contains("2 skipped")));
    view.apply(Action::Preview, false);
    let other = view.items[0].choice.clone();
    assert_eq!(view.apply(Action::Confirm(other), false), None);
    assert_eq!(
        view.apply(Action::Confirm(choice.clone()), false),
        Some(Effect::Import(choice.clone()))
    );
    for action in [
        Action::Confirm(choice.clone()),
        Action::Close,
        Action::Refresh,
        Action::Back,
    ] {
        assert_eq!(view.apply(action, false), None);
    }
}

#[test]
fn a_failed_revision_requires_refresh_and_a_new_review() {
    let mut view = Review::default();
    view.append(&source("a"), scan(1));
    let old = view.items[0].choice.clone();
    view.apply(Action::Choose(old.clone()), false);
    view.apply(Action::Preview, false);
    view.phase = Phase::Failed("History changed".into());
    assert_eq!(view.apply(Action::Close, false), Some(Effect::Close));
    assert_eq!(view.apply(Action::Confirm(old.clone()), false), None);
    assert_eq!(view.apply(Action::Refresh, false), Some(Effect::Refresh));
    assert!(view.selected().is_none());
    let mut result = scan(2).unwrap();
    result.entries[0].revision = "new".into();
    view.append(&source("a"), Ok(result));
    assert_eq!(view.apply(Action::Choose(old.clone()), false), None);
    assert_eq!(view.apply(Action::Preview, false), None);
    assert_eq!(view.apply(Action::Confirm(old.clone()), false), None);
}

#[test]
fn unreadable_profiles_do_not_hide_a_successful_empty_scan() {
    let mut view = Review::default();
    view.append(&source("a"), Err("Unavailable".into()));
    assert!(!view.readable);
    assert_eq!(view.apply(Action::Refresh, true), None);
    view.append(&source("b"), Ok(ExternalSessions::default()));
    assert!(view.readable && view.items.is_empty());
    assert!(view.notices.iter().any(|n| n.contains("Couldn’t read a")));
}

#[test]
fn a_slow_profile_cannot_overlap_confirmation_or_discard_completed_results() {
    let mut view = Review::default();
    view.append(&source("first"), scan(1));
    let choice = view.items[0].choice.clone();
    view.apply(Action::Choose(choice.clone()), true);
    assert_eq!(view.apply(Action::Preview, true), None);
    assert_eq!(view.apply(Action::Confirm(choice.clone()), true), None);
    assert_eq!(view.apply(Action::Close, true), Some(Effect::Close));

    view.timed_out(&source("slow"));
    assert_eq!(view.checked, 2);
    assert_eq!(view.apply(Action::Preview, true), None);
    view.append(&source("last"), scan(2));
    assert_eq!(view.items.len(), 2);
    assert_eq!(view.checked, 3);
    assert!(view.notices.iter().any(|n| n.contains("timed out")));
    assert_eq!(view.apply(Action::Preview, false), Some(Effect::Redraw));
    assert_eq!(
        view.apply(Action::Confirm(choice.clone()), false),
        Some(Effect::Import(choice))
    );
}
