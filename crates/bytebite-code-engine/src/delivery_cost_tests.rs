//! How much history work one delivered provider event costs.
use super::commit_meter::{CommitMeter, Work};
use super::history_paging_tests::{live_engine_fixture, start_live_turn};
use super::history_store::HistoryStore;
use super::provider_ingest::UsageReport;
use bytebite_code_contracts::{
    EngineEvent, EngineUpdate, ItemKind, TurnContextUsage, WorkItem, WorkStatus,
};
use bytebite_code_provider::protocol::{ProviderEvent, SubagentEvent};

fn tool(reference: &str, output: &str, completed: bool) -> ProviderEvent {
    ProviderEvent::ItemUpdated {
        completed,
        reference: reference.into(),
        item_kind: ItemKind::Tool,
        text: String::new(),
        work: Some(WorkItem {
            title: "Read".into(),
            status: if completed {
                WorkStatus::Succeeded
            } else {
                WorkStatus::Running
            },
            output: output.into(),
            output_dropped_bytes: 0,
            action: None,
            changes: vec![],
        }),
    }
}

fn usage(used: u32) -> ProviderEvent {
    ProviderEvent::UsageUpdated {
        usage: None,
        context: Some(TurnContextUsage {
            used_tokens: used,
            max_tokens: Some(1000),
            prompt_cache_minutes: None,
        }),
    }
}

fn text(text: &str) -> ProviderEvent {
    ProviderEvent::Text { text: text.into() }
}

fn updates(events: &mut tokio::sync::broadcast::Receiver<EngineEvent>) -> Vec<EngineUpdate> {
    std::iter::from_fn(|| events.try_recv().ok())
        .map(|event| event.update)
        .collect()
}

#[test]
fn a_running_tools_growing_output_commits_nothing_until_it_ends() {
    let (dir, engine, session, turn) = live_engine_fixture();
    let ingest = |event| engine.ingest(&session, &turn, event);
    let meter = CommitMeter::start(&engine);
    for n in 0..3 {
        ingest(tool(&format!("warm-{n}"), "", false));
        ingest(tool(&format!("warm-{n}"), "done", true));
        ingest(usage(n + 1));
    }
    meter.take();
    ingest(tool("a", "", false));
    let started = meter.take();
    let long_ago = super::now() - 60_000.0;
    {
        let mut state = engine.0.state.lock().unwrap();
        let summary = &mut state.sessions.get_mut(&session).unwrap().summary;
        summary.last_activity_at_ms = long_ago;
    }
    let mut events = engine.subscribe().events;
    for n in 1..=10 {
        ingest(tool("a", &"line\n".repeat(n), false));
    }
    assert_eq!(meter.take(), Work::default(), "live output saves nothing");
    let mut shown = updates(&mut events);
    // The first one also moves the Session's activity, the others not yet.
    let EngineUpdate::SessionPreviewChanged {
        last_activity_at_ms: Some(active),
        ..
    } = shown.remove(1)
    else {
        panic!("{shown:?}");
    };
    assert!(active > long_ago);
    assert_eq!(shown.len(), 10);
    let EngineUpdate::ItemChanged { item, .. } = &shown[9] else {
        panic!("{shown:?}");
    };
    assert_eq!(
        item.work.as_ref().unwrap().output.preview,
        "line\n".repeat(10)
    );
    ingest(tool("a", &"line\n".repeat(10), false));
    assert!(
        updates(&mut events).is_empty(),
        "a repeat shows nothing new"
    );

    ingest(tool("a", &"line\n".repeat(10), true));
    let ended = meter.take();
    ingest(usage(100));
    let used = meter.take();
    println!("start {started:?}\nend {ended:?}\nusage {used:?}");
    for work in [started, ended, used] {
        assert_eq!((work.commits, work.compiled), (1, 2), "{work:?}");
    }
    // 34, 31 and 24 when every field was looked up and retired each time.
    assert!(started.statements <= 26, "{started:?}");
    assert!(ended.statements <= 25, "{ended:?}");
    assert!(used.statements <= 18, "{used:?}");
    drop(meter);
    drop(engine);
    let saved = HistoryStore::open(dir.path()).unwrap().load_history();
    let item = saved.unwrap().sessions[0]
        .items
        .iter()
        .find(|item| item.provider_reference.as_deref() == Some("a"))
        .cloned()
        .unwrap();
    assert!(item.completed);
    assert_eq!(item.work.unwrap().output, "line\n".repeat(10));
}

#[test]
fn a_send_writes_few_pages_into_a_long_history() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    {
        // Enough saved texts that one page of an index holds few of them.
        let state = engine.0.state.lock().unwrap();
        let store = state.store.as_ref().unwrap();
        store
            .connection
            .execute_batch(
                "CREATE TEMP TABLE filler AS WITH n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<20000)
                   SELECT lower(hex(randomblob(18))) id FROM n;
                 INSERT INTO paging_texts SELECT id,'other',id,'text',id,1,'x' FROM filler;
                 INSERT INTO paging_text_parts SELECT id,0,0,'x' FROM filler;",
            )
            .unwrap();
    }
    let meter = CommitMeter::start(&engine);
    // Any one change can also split a page, so the cheapest of several counts.
    let ended = (0..8)
        .map(|n| {
            engine.ingest(&session, &turn, tool(&format!("sent-tool-{n}"), "", false));
            meter.take();
            engine.ingest(
                &session,
                &turn,
                tool(&format!("sent-tool-{n}"), "done", true),
            );
            meter.take().pages
        })
        .min()
        .unwrap();
    let sent = (0..8)
        .map(|n| {
            start_live_turn(&engine, &session, &format!("turn-sent-{n}"));
            let work = meter.take();
            assert_eq!(work.commits, 1, "{work:?}");
            work.pages
        })
        .min()
        .unwrap();
    // 31 and 12 when every text had a random identity and an ending Item wrote
    // the indexes it did not change.
    assert!(sent <= 28, "{sent}");
    assert!(ended <= 11, "{ended}");
}

#[test]
fn a_streaming_reply_moves_its_preview_without_a_session_summary() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(&session, &turn, text("Hi"));
    let meter = CommitMeter::start(&engine);
    let mut events = engine.subscribe().events;
    for _ in 0..60 {
        engine.ingest(&session, &turn, text(" more"));
    }
    assert_eq!(meter.take(), Work::default());
    let mut previews = vec![];
    for update in updates(&mut events) {
        match update {
            EngineUpdate::ContentAppended { .. } => {}
            EngineUpdate::SessionPreviewChanged { preview, .. } => previews.push(preview.unwrap()),
            other => panic!("a fragment published {other:?}"),
        }
    }
    assert_eq!(previews[0], "Hi more");
    // The line is cut at 160 bytes, and fragments past that say nothing of it.
    assert_eq!(previews.len(), 32);
    assert_eq!(
        engine.subscribe().snapshot.sessions[0].latest_turn_preview,
        previews.pop()
    );
}

#[test]
fn a_finished_block_and_its_usage_share_one_commit() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    let progress = || {
        let state = engine.0.state.lock().unwrap();
        state.sessions[&session].detail.turns[0].progress.clone()
    };
    let meter = CommitMeter::start(&engine);
    let ingest = |event, usage: &mut Option<UsageReport>| {
        engine.ingest_reported(&session, &turn, None, event, true, usage);
    };
    let report = |used_tokens| UsageReport {
        usage: None,
        context: Some(TurnContextUsage {
            used_tokens,
            max_tokens: Some(1000),
            prompt_cache_minutes: None,
        }),
    };
    let mut usage = Some(report(40));
    ingest(tool("a", "done", true), &mut usage);
    assert!(usage.is_none());
    assert_eq!(meter.take().commits, 1);
    assert_eq!(progress().unwrap().context.unwrap().used_tokens, 40);

    // A late, unfinished repeat is refused, and its neighbour is not lost.
    let mut usage = Some(report(50));
    ingest(tool("a", "again", false), &mut usage);
    assert!(usage.is_some());
    assert_eq!(meter.take().commits, 0);
}

#[test]
fn a_childs_work_costs_the_same_after_a_long_transcript() {
    let (_dir, engine, session, turn) = live_engine_fixture();
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Subagent {
            event: SubagentEvent {
                reference: "child".into(),
                title: Some("Child".into()),
                ..SubagentEvent::default()
            },
        },
    );
    let reply = |n: usize| {
        engine.ingest(
            &session,
            &turn,
            ProviderEvent::Child {
                child: "child".into(),
                event: Box::new(ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: format!("reply-{n}"),
                    item_kind: ItemKind::AssistantMessage,
                    text: "Done.".into(),
                    work: None,
                }),
            },
        );
    };
    (0..10).for_each(reply);
    let meter = CommitMeter::start(&engine);
    reply(10);
    let short = meter.take();
    (11..500).for_each(reply);
    meter.take();
    reply(500);
    let long = meter.take();
    println!("short {short:?}\nlong {long:?}");
    assert_eq!(short.statements, long.statements);
    assert!(long.steps <= short.steps + 50, "{short:?} {long:?}");
}
