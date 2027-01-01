//! What a subagent's page tells, in reading order: its brief, its result and its
//! work. From a second Turn on, the page is the child's conversation instead.
mod view;
use super::list::{self, Agents};
use crate::{history::tools, tool_run};
use bytebite_code_contracts::{
    HistoryItem, HistoryTextValue, HistoryWindow, Subagent, SubagentFact, SubagentOrigin,
    SubagentState,
};
use gpui::{FollowMode, ListAlignment, ListState, SharedString, px};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

/// A longer text is read in the child's own Session.
const WHOLE: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Block {
    Brief(SharedString),
    Result(SharedString),
    Failure(SharedString),
    /// The last message of a child whose work does not show it.
    Progress(SharedString),
    Activity,
    Prompt {
        id: String,
        from: Option<&'static str>,
        text: SharedString,
    },
    Reply {
        id: String,
        text: SharedString,
    },
    Run {
        items: Vec<HistoryItem>,
        active: bool,
    },
    Agent {
        provider: Option<String>,
        title: String,
        state: SubagentState,
    },
    Note(SharedString),
    Older,
    Newer,
}

impl Block {
    #[cfg(feature = "driver")]
    fn words(&self) -> Option<&str> {
        match self {
            Self::Brief(text)
            | Self::Result(text)
            | Self::Failure(text)
            | Self::Progress(text)
            | Self::Note(text)
            | Self::Prompt { text, .. }
            | Self::Reply { text, .. } => Some(text),
            _ => None,
        }
    }
}

pub(in crate::inspector) struct Report {
    /// The child alone, so that its page follows what its row would.
    pub(in crate::inspector) agents: Agents,
    pub(super) blocks: Vec<Block>,
    /// The Session and the epoch that hold the texts of its calls.
    pub(super) session: String,
    pub(super) epoch: String,
    /// Where the links of its messages lead, if the panel can open files there.
    pub(super) workspace: Option<String>,
    pub(super) role: Option<String>,
    pub(super) conversation: bool,
}

/// What the reader opened on a page, and the texts that it needed. It outlives
/// every new read of the page.
#[derive(Default)]
pub(in crate::inspector) struct Reading {
    list: Option<ListState>,
    opened: HashSet<String>,
    /// Folded texts that are higher than their fold, as last laid out.
    tall: HashMap<String, bool>,
    /// None for a text that could not be read.
    fields: HashMap<String, (HistoryTextValue, Option<SharedString>)>,
}

pub(super) fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.trim().is_empty())
}

pub(super) fn result(child: &Subagent) -> Option<&str> {
    match child.state {
        SubagentState::Running => None,
        SubagentState::Completed => present(&child.result).or_else(|| present(&child.last_message)),
        _ => present(&child.result),
    }
}

/// "Antigravity does not report this subagent's messages or how it ended."
fn unreported(child: &Subagent, provider: &str) -> Option<String> {
    let words: Vec<_> = (child.unreported.iter())
        .map(|fact| match fact {
            SubagentFact::Brief => "its brief",
            SubagentFact::Messages => "its messages",
            SubagentFact::Outcome if child.state == SubagentState::Running => "its outcome",
            SubagentFact::Outcome => "how it ended",
        })
        .collect();
    let (last, before) = words.split_last()?;
    let list = match before {
        [] => (*last).to_owned(),
        before => format!("{} or {last}", before.join(", ")),
    };
    let list = match list.strip_prefix("its ") {
        Some(rest) => format!("this subagent's {rest}"),
        None => list,
    };
    Some(format!("{provider} does not report {list}."))
}

fn tokens(count: u64) -> String {
    if count < 1000 {
        format!("{count} tokens")
    } else {
        format!("{}k tokens", (count + 500) / 1000)
    }
}

/// The page of a child around its `work`, which a conversation tells in full.
pub(super) fn blocks(
    child: &Subagent,
    provider: &str,
    work: Vec<Block>,
    conversation: bool,
) -> Vec<Block> {
    let text = |text: &str| SharedString::from(text.to_owned());
    let mut blocks = Vec::new();
    if !conversation {
        blocks.extend(present(&child.brief).map(|brief| Block::Brief(text(brief))));
        let spoke = work
            .iter()
            .any(|block| matches!(block, Block::Reply { .. }));
        if child.state == SubagentState::Running && !spoke {
            blocks.extend(present(&child.last_message).map(|last| Block::Progress(text(last))));
        }
        blocks.extend(result(child).map(|result| Block::Result(text(result))));
    }
    blocks.extend(present(&child.failure).map(|failure| Block::Failure(text(failure))));
    if work.iter().any(|block| !matches!(block, Block::Note(_))) {
        blocks.push(Block::Activity);
    }
    blocks.extend(work);
    let note = |words: String| Block::Note(words.into());
    blocks.extend(list::outcome(child).map(|words| note(words.into())));
    blocks.extend(unreported(child, list::provider_name(provider)).map(note));
    blocks.extend(child.total_tokens.map(|count| note(tokens(count))));
    if blocks.is_empty() {
        blocks.push(note("No output available.".into()));
    }
    blocks
}

/// Calls that follow each other share one line.
pub(super) fn add_call(blocks: &mut Vec<Block>, item: HistoryItem, active: bool) {
    if tool_run::hollow(&item) {
        return;
    }
    if let Some(Block::Run { items, .. }) = blocks.last_mut()
        && items
            .last()
            .is_some_and(|last| last.turn_id == item.turn_id)
    {
        items.push(item);
    } else {
        blocks.push(Block::Run {
            items: vec![item],
            active,
        });
    }
}

fn run_id(items: &[HistoryItem]) -> String {
    format!("run-{}", items.first().map_or("", |item| item.id.as_str()))
}

fn call_id(item: &HistoryItem) -> String {
    format!("call-{}", item.id)
}

/// The blocks between the first and the last that changed, and how many stand
/// there now.
fn changed(old: &[Block], new: &[Block]) -> (Range<usize>, usize) {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = (old[start..].iter().rev())
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (start..old.len() - end, new.len() - end - start)
}

impl Report {
    pub(super) fn new(
        (agents, workspace): (Agents, Option<String>),
        child: &Subagent,
        (epoch, session): (&str, &str),
        work: Vec<Block>,
        conversation: bool,
    ) -> Self {
        let provider = present(&child.provider)
            .unwrap_or(agents.provider())
            .to_owned();
        Self {
            blocks: blocks(child, &provider, work, conversation),
            agents,
            session: session.into(),
            epoch: epoch.into(),
            workspace,
            role: present(&child.role)
                .filter(|_| child.origin != Some(SubagentOrigin::Delegated))
                .map(str::to_owned),
            conversation,
        }
    }

    /// Keeps the reader's place while the page is read again. A conversation
    /// starts at its end and follows it there until the reader scrolls back.
    pub(in crate::inspector) fn place(
        &self,
        old: Option<&Self>,
        reading: &mut Reading,
        window: Option<&HistoryWindow>,
    ) {
        let follow = self.conversation && matches!(window, Some(HistoryWindow::Latest));
        let count = self.blocks.len();
        let list = match (&reading.list, old) {
            (Some(list), Some(old)) => {
                let (range, now) = changed(&old.blocks, &self.blocks);
                if range.len() != now {
                    list.splice(range, now);
                } else if now > 0 {
                    list.remeasure_items(range);
                }
                if follow && !old.conversation {
                    list.set_follow_mode(FollowMode::Tail);
                }
                return;
            }
            // The page was dropped while it was out of sight.
            (Some(list), None) => {
                let (top, following) = (list.logical_scroll_top(), list.is_following_tail());
                list.reset(count);
                if following {
                    list.set_follow_mode(FollowMode::Tail);
                } else {
                    list.scroll_to(top);
                }
                return;
            }
            (None, _) => ListState::new(count, ListAlignment::Top, px(400.)),
        };
        if follow {
            list.set_follow_mode(FollowMode::Tail);
        } else if matches!(window, Some(HistoryWindow::Before { .. })) {
            // Earlier messages are read from where the later ones began.
            list.scroll_to_end();
        }
        reading.list = Some(list);
    }

    /// The texts that the opened calls show and the page holds only a part of.
    fn partial(&self, reading: &Reading) -> Vec<(String, HistoryTextValue)> {
        let runs = self.blocks.iter().filter_map(|block| match block {
            Block::Run { items, .. } => Some(items),
            _ => None,
        });
        runs.flatten()
            .filter(|item| reading.opened.contains(&call_id(item)))
            .flat_map(|item| {
                let named = |name: &str| format!("{name}-{}", item.id);
                [
                    tools::input(item).map(|value| (named("input"), value)),
                    tools::output(item).map(|value| (named("output"), value)),
                ]
            })
            .flatten()
            .filter(|(_, value)| !value.complete && whole(value))
            .filter(|(name, value)| {
                (reading.fields.get(name)).is_none_or(|(read, _)| read != *value)
            })
            .map(|(name, value)| (name, value.clone()))
            .collect()
    }

    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn says(&self, words: &str) -> bool {
        self.blocks.iter().any(|block| block.words() == Some(words))
    }

    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn mentions(&self, words: &str) -> bool {
        (self.blocks.iter()).any(|block| block.words().is_some_and(|text| text.contains(words)))
    }

    #[cfg(feature = "driver")]
    pub(in crate::inspector) fn briefed(&self, words: &str) -> bool {
        (self.blocks.first())
            .is_some_and(|block| matches!(block, Block::Brief(_)) && block.words() == Some(words))
    }
}

/// Whether the page reads the rest of a text that it holds only a part of.
pub(super) fn whole(value: &HistoryTextValue) -> bool {
    value.byte_length.parse::<usize>().is_ok_and(|n| n <= WHOLE)
}

#[cfg(test)]
pub(in crate::inspector) mod tests {
    use super::*;
    use crate::inspector::Page;
    use serde_json::json;

    fn child(state: &str) -> Subagent {
        serde_json::from_value(json!({
            "title": "Review", "state": state, "startedAtMs": 0, "origin": "delegated",
            "brief": "Find the cause", "lastMessage": "Public update"
        }))
        .unwrap()
    }

    /// A page with every kind of block that a child at work can have.
    pub(in crate::inspector) fn sample(conversation: bool) -> Page {
        let mut item = command("child", "one");
        item.work = None;
        let mut report = child("running");
        report.provider = Some("Codex".into());
        report.brief = Some("Find the **cause** of the failing queue test.\n\n".repeat(6));
        item.subagent = Some(report.clone());
        let mut agents = Agents::default();
        agents.entries = vec![list::Entry::new("epoch", "parent", &item).unwrap()];
        let mut work = Vec::new();
        if conversation {
            work.push(Block::Older);
            work.push(Block::Prompt {
                id: "prompt".into(),
                from: Some("From parent session"),
                text: "Check the restart as well.".into(),
            });
        }
        add_call(&mut work, command("a", "one"), true);
        add_call(&mut work, command("b", "one"), true);
        work.push(reply(
            "### Cause\n\n1. `pause_holds_head` finds **Running**.",
        ));
        work.push(Block::Agent {
            provider: None,
            title: "Read the queue".into(),
            state: SubagentState::Completed,
        });
        work.push(Block::Note("Open the session to see earlier work.".into()));
        Page {
            title: "Review".into(),
            report: Some(Report::new(
                (agents, None),
                &report,
                ("epoch", "parent"),
                work,
                conversation,
            )),
            ..Default::default()
        }
    }

    pub(in crate::inspector) fn folds_its_brief(reading: &Reading) -> bool {
        reading.tall.get("brief") == Some(&true)
    }

    fn reply(text: &str) -> Block {
        Block::Reply {
            id: text.into(),
            text: text.to_owned().into(),
        }
    }

    fn command(id: &str, turn: &str) -> HistoryItem {
        let value = |text: &str| {
            json!({"preview": text, "complete": true, "byteLength": text.len().to_string(),
                "textRef": {"id": text, "revision": "1"}})
        };
        serde_json::from_value(json!({
            "id": id, "turnId": turn, "sessionId": "s", "position": 1,
            "kind": "commandExecution", "completed": true, "createdAtMs": 1, "text": value(""),
            "work": {"title": value("ls"), "status": "succeeded", "output": value(""),
                "outputDroppedBytes": 0, "changeCount": 0}
        }))
        .unwrap()
    }

    #[test]
    fn an_update_becomes_a_result_only_on_success() {
        let update = SharedString::from("Public update");
        let told = |state: &str| blocks(&child(state), "Codex", Vec::new(), false);
        assert!(told("running").contains(&Block::Progress(update.clone())));
        assert!(told("completed").contains(&Block::Result(update.clone())));
        let failed = told("failed");
        assert!(!failed.iter().any(|block| matches!(block, Block::Result(_))));
        // A message in its work is not repeated above it.
        let spoke = blocks(&child("running"), "Codex", vec![reply("So far")], false);
        assert!(!spoke.contains(&Block::Progress(update)));
    }

    #[test]
    fn a_conversation_does_not_repeat_its_first_brief_and_last_reply() {
        let work = vec![reply("Done")];
        assert_eq!(
            blocks(&child("completed"), "Codex", work, true),
            [Block::Activity, reply("Done")]
        );
    }

    #[test]
    fn a_page_says_what_its_provider_does_not_report() {
        let mut lost = child("ended");
        lost.unreported = vec![SubagentFact::Messages, SubagentFact::Outcome];
        lost.total_tokens = Some(24_300);
        assert_eq!(
            unreported(&lost, "Antigravity").as_deref(),
            Some("Antigravity does not report this subagent's messages or how it ended.")
        );
        let last = blocks(&lost, "Antigravity", Vec::new(), false).pop();
        assert_eq!(last, Some(Block::Note("24k tokens".into())));
    }

    #[test]
    fn calls_share_a_line_until_something_else_happens() {
        let mut work = Vec::new();
        add_call(&mut work, command("a", "one"), false);
        add_call(&mut work, command("b", "one"), false);
        work.push(reply("So far"));
        add_call(&mut work, command("c", "one"), false);
        add_call(&mut work, command("d", "two"), true);
        let runs: Vec<_> = (work.iter())
            .filter_map(|block| match block {
                Block::Run { items, .. } => Some(items.len()),
                _ => None,
            })
            .collect();
        assert_eq!(runs, [2, 1, 1]);
    }

    #[test]
    fn a_new_read_touches_only_the_blocks_that_changed() {
        let old = [Block::Activity, reply("a"), reply("b")];
        let grown = [Block::Activity, reply("a"), reply("b"), reply("c")];
        assert_eq!(changed(&old, &old), (3..3, 0));
        assert_eq!(changed(&old, &grown), (3..3, 1));
        let other = [Block::Activity, reply("x"), reply("b")];
        assert_eq!(changed(&old, &other), (1..2, 1));
        assert_eq!(changed(&[reply("a"), reply("a")], &[reply("a")]), (1..2, 0));
    }
}
