use super::*;
// The gpui glob otherwise shadows the standard test attribute.
use ::core::prelude::v1::test;
use gpui::TestAppContext;

fn heading(key: &str, count: usize) -> Row {
    Row::Heading {
        source: 0,
        show_count: true,
        key: format!("activity:{key}"),
        title: key.into(),
        count,
        project: None,
        folded: None,
    }
}

fn card(id: &str) -> Row {
    Row::Session {
        source: 0,
        session: id.into(),
        index: 0,
        background: Default::default(),
        layout: "reply",
    }
}

#[test]
fn a_section_is_passed_once_its_last_card_is_gone() {
    let passed = |rows: &[Row], top| super::passed(rows, top).collect::<Vec<_>>();
    let rows = [
        heading("needs-you", 1),
        card("a"),
        heading("working", 2),
        card("b"),
        card("c"),
        heading("2027-01-02", 2),
        card("d"),
        card("e"),
    ];
    assert!(passed(&rows, 0).is_empty());
    assert!(passed(&rows, 1).is_empty());
    assert_eq!(passed(&rows, 2), [0]);
    // One Working card still shows.
    assert_eq!(passed(&rows, 4), [0]);
    assert_eq!(passed(&rows, 5), [0, 2]);
    // A day is never listed.
    assert_eq!(passed(&rows, 7), [0, 2]);
    // A folded section has only its heading.
    let folded = [heading("working", 9), heading("today", 1), card("d")];
    assert_eq!(passed(&folded, 1), [0]);
}

#[gpui::test]
fn a_glide_ends_on_the_heading_whatever_it_passes(cx: &mut TestAppContext) {
    struct Rows(ListState);
    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                list(self.0.clone(), |index, _, _| {
                    // Headings are lower than the cards between them.
                    let height = if index % 5 == 0 { 42. } else { 70. };
                    div().h(px(height)).into_any_element()
                })
                .size_full(),
            )
        }
    }
    let list = ListState::new(60, ListAlignment::Top, px(240.)).with_uniform_item_height(px(70.));
    let (_, cx) = cx.add_window_view(|_, _| Rows(list.clone()));
    cx.simulate_resize(size(px(300.), px(400.)));
    cx.run_until_parked();
    list.scroll_to(ListOffset {
        item_ix: 40,
        offset_in_item: px(10.),
    });
    cx.run_until_parked();
    let from = offset(&list);
    approach(&list, 5, 0.5);
    let half = offset(&list);
    assert!(half < from && list.logical_scroll_top().item_ix > 5);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    approach(&list, 5, 0.);
    assert_eq!(
        list.logical_scroll_top(),
        ListOffset {
            item_ix: 5,
            offset_in_item: px(0.)
        }
    );
}

/// The pill in the whole window. Set `BYTEBITE_CODE_NOTICE_PICTURES` to a folder to keep pictures.
#[cfg(all(feature = "driver", target_os = "macos"))]
mod window {
    use super::*;
    use crate::desktop::test_window::{Shown, on_a_window};
    // The gpui glob otherwise shadows the standard test attribute.
    use ::core::prelude::v1::test;

    fn picture(shown: &mut Shown, name: &str) {
        let Some(folder) = std::env::var_os("BYTEBITE_CODE_NOTICE_PICTURES") else {
            return;
        };
        let window = shown.window.into();
        let image = shown.cx.capture_screenshot(window).unwrap();
        let file = std::path::PathBuf::from(folder).join(format!("activity-pill-{name}.png"));
        image.save(file).unwrap();
    }

    fn session(id: &str, title: &str, age_ms: i64, more: Value) -> Value {
        let at = chrono::Utc::now().timestamp_millis() - age_ms;
        let mut session = json!({
            "id":id,"title":title,"workspace":"/test","provider":"codex",
            "providerInstance":"codex","createdAtMs":at,"lastActivityAtMs":at,
            "latestTurnStatus":"completed","pendingRequests":0,
            "latestModelSelection":{"provider":"codex","model":"test"}
        });
        for (key, value) in more.as_object().unwrap() {
            session[key] = value.clone();
        }
        session
    }

    fn add(shown: &mut Shown, session: Value) {
        shown.event(json!({"kind":"sessionChanged","session":session}));
    }

    fn appearance(shown: &mut Shown, mode: &str, motion: &str) {
        shown.event(json!({"kind":"settingChanged","setting":{
            "key":"appearance","value":{"motion":motion,"mode":mode}}}));
    }

    fn activity(shown: &mut Shown) {
        appearance(shown, "light", "reduced");
        shown.event(json!({"kind":"settingChanged","setting":{
            "key":SIDEBAR,"value":{"view":"activity"}}}));
        let waits = json!({"pendingRequests":1});
        add(shown, session("asks", "Add idempotency keys", 1_000, waits));
        let works = json!({"latestTurnStatus":"working"});
        add(
            shown,
            session("w1", "Summarize the notes", 2_000, works.clone()),
        );
        add(shown, session("w2", "Map the states", 3_000, works));
        add(
            shown,
            session("new", "Design reference", 4_000, json!({"unread":true})),
        );
        for index in 0..30 {
            let title = format!("Earlier work {index}");
            let age = 3_600_000 * (40 + index);
            add(
                shown,
                session(&format!("old{index}"), &title, age, json!({})),
            );
        }
    }

    /// Titles and counts that the pill shows now.
    fn pill(shown: &mut Shown) -> Vec<(String, usize)> {
        shown.read(|this, cx| {
            let rail = this.sidebar.read(cx);
            let top = rail.sidebar_list.logical_scroll_top().item_ix;
            passed(&rail.sidebar_rows, top)
                .map(|at| match &rail.sidebar_rows[at] {
                    Row::Heading { title, count, .. } => (title.clone(), *count),
                    _ => unreachable!(),
                })
                .collect()
        })
    }

    fn pointer(shown: &mut Shown, event: PlatformInput) {
        (shown.window)
            .update(&mut shown.cx, |_, window, cx| {
                window.dispatch_event(event, cx)
            })
            .unwrap();
        shown.settle();
    }

    fn middle(shown: &mut Shown) -> Point<Pixels> {
        let list = shown.read(|this, cx| this.sidebar.read(cx).sidebar_list.viewport_bounds());
        point(list.center().x, list.top() + px(14.))
    }

    fn wheel(shown: &mut Shown, delta: f32) {
        let position = middle(shown);
        pointer(
            shown,
            PlatformInput::Scroll(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
                ..Default::default()
            }),
        );
    }

    fn press(shown: &mut Shown, position: Point<Pixels>) {
        let button = MouseButton::Left;
        let modifiers = Modifiers::default();
        pointer(
            shown,
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..Default::default()
            }),
        );
        pointer(
            shown,
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position,
                modifiers,
                click_count: 1,
                first_mouse: false,
            }),
        );
        pointer(
            shown,
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position,
                modifiers,
                click_count: 1,
            }),
        );
    }

    fn top_row(shown: &mut Shown) -> Option<String> {
        shown.read(|this, cx| {
            let rail = this.sidebar.read(cx);
            match rail
                .sidebar_rows
                .get(rail.sidebar_list.logical_scroll_top().item_ix)
            {
                Some(Row::Heading { key, .. }) => Some(key.clone()),
                _ => None,
            }
        })
    }

    #[test]
    fn work_above_stays_in_sight_and_one_press_returns_to_it() {
        on_a_window(
            "desktop::sidebar::passed::tests::window::work_above_stays_in_sight_and_one_press_returns_to_it",
            |shown| {
                activity(shown);
                assert!(pill(shown).is_empty());
                picture(shown, "top");
                wheel(shown, -700.);
                let all = |working, done| {
                    vec![
                        ("Needs you".to_owned(), 1),
                        ("Working".to_owned(), working),
                        ("Done".to_owned(), done),
                    ]
                };
                assert_eq!(pill(shown), all(2, 1));
                picture(shown, "light");

                // A Turn that ends above changes the counts. The cards in view stay.
                let place = |shown: &mut Shown| {
                    shown.read(|this, cx| {
                        let rail = this.sidebar.read(cx);
                        let top = rail.sidebar_list.logical_scroll_top();
                        let Row::Session { session, .. } = &rail.sidebar_rows[top.item_ix] else {
                            panic!("no card at the top");
                        };
                        (session.clone(), top.offset_in_item)
                    })
                };
                let before = place(shown);
                let ended = json!({"unread":true});
                add(shown, session("w2", "Map the states", 500, ended));
                assert_eq!(pill(shown), all(1, 2));
                assert_eq!(place(shown), before);

                // The wheel works over the pill, and a press beside it reaches no other section.
                let selected = shown.read(|this, cx| this.state(cx).session.clone());
                wheel(shown, -60.);
                assert_eq!(pill(shown), all(1, 2));
                appearance(shown, "dark", "reduced");
                picture(shown, "dark");

                // Working stands in the middle.
                let focused = |shown: &mut Shown| {
                    (shown.window)
                        .update(&mut shown.cx, |_, window, cx| window.focused(cx))
                        .unwrap()
                };
                let writing = focused(shown);
                assert!(writing.is_some());
                let at = middle(shown);
                press(shown, at);
                assert!(focused(shown) == writing);
                assert_eq!(top_row(shown).as_deref(), Some("activity:working"));
                assert_eq!(pill(shown), [("Needs you".to_owned(), 1)]);
                assert_eq!(
                    shown.read(|this, cx| this.state(cx).session.clone()),
                    selected
                );
                picture(shown, "returned");
            },
        );
    }

    #[test]
    fn a_folded_section_opens_when_the_list_returns_to_it() {
        on_a_window(
            "desktop::sidebar::passed::tests::window::a_folded_section_opens_when_the_list_returns_to_it",
            |shown| {
                activity(shown);
                // With motion the list takes its way there.
                appearance(shown, "light", "full");
                shown.act(|this, _, cx| {
                    this.sidebar.update(cx, |rail, cx| {
                        rail.collapsed.insert("activity:working".into());
                        rail.rebuild_sidebar(cx);
                        cx.notify();
                    });
                });
                wheel(shown, -700.);
                assert_eq!(pill(shown).len(), 3);
                let at = middle(shown);
                press(shown, at);
                std::thread::sleep(Duration::from_millis(300));
                shown.settle();
                assert_eq!(top_row(shown).as_deref(), Some("activity:working"));
                assert!(!shown.read(|this, cx| {
                    (this.sidebar.read(cx).collapsed).contains("activity:working")
                }));
            },
        );
    }
}
