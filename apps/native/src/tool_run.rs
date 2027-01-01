//! What tool calls did, in the words of a run's header and of its lines. The
//! conversation and a subagent's page tell it the same way.
mod called;
use crate::history::tools;
use bytebite_code_contracts::ToolActionKind::{
    Command, Create, Edit, List, Mcp, Read, Search, Web,
};
use bytebite_code_contracts::{HistoryItem, ItemKind, ToolAction, ToolActionKind, WorkStatus};
use std::collections::{HashMap, HashSet};

pub fn call(item: &HistoryItem) -> bool {
    item.work.is_some()
        && matches!(
            item.kind,
            ItemKind::CommandExecution
                | ItemKind::Tool
                | ItemKind::WebSearch
                | ItemKind::McpToolCall
                | ItemKind::FileChange
        )
}

/// An edit that left every file as it was has nothing to tell.
pub fn hollow(item: &HistoryItem) -> bool {
    item.kind == ItemKind::FileChange
        && item
            .work
            .as_ref()
            .is_some_and(|work| work.status == WorkStatus::Succeeded && work.change_count == 0)
}

fn family(item: &HistoryItem) -> ToolActionKind {
    item.work
        .as_ref()
        .and_then(|w| w.action.as_ref())
        .map(|a| a.kind)
        .unwrap_or(match item.kind {
            ItemKind::CommandExecution => Command,
            ItemKind::WebSearch => Web,
            ItemKind::FileChange => Edit,
            _ => Mcp,
        })
}

/// A call of a server's tool, apart from the tools a provider brings along.
fn mcp(item: &HistoryItem) -> bool {
    match item.work.as_ref().and_then(|work| work.action.as_ref()) {
        Some(action) => action.kind == Mcp,
        None => item.kind == ItemKind::McpToolCall,
    }
}

pub fn glyph(item: &HistoryItem) -> &'static str {
    match family(item) {
        Command => "terminal",
        Read => "book-open",
        List => "folder",
        Search => "search",
        Edit | Create => "pencil",
        Web => "globe",
        Mcp if mcp(item) => "mcp",
        Mcp => "tools",
    }
}

/// A run of one kind keeps its glyph. Otherwise changed files tell the most,
/// and then files that were only explored.
pub fn run_glyph(items: &[&HistoryItem]) -> &'static str {
    let Some(first) = items.first().map(|item| glyph(item)) else {
        return "brain";
    };
    let any = |glyphs: &[&str]| items.iter().any(|item| glyphs.contains(&glyph(item)));
    if items.iter().all(|item| glyph(item) == first) {
        first
    } else if any(&["pencil"]) {
        "pencil"
    } else if any(&["book-open", "folder", "search"]) {
        "search"
    } else {
        "tools"
    }
}

/// What a call was made on, without its verb.
pub fn target(item: &HistoryItem) -> Option<String> {
    let work = item.work.as_ref()?;
    let named = work.action.as_ref().map(|action| action.target.as_str());
    let name = named
        .filter(|name| !name.is_empty())
        .or_else(|| work.title.preview.lines().next())
        .filter(|name| !name.is_empty())?;
    Some(if mcp(item) {
        called::target(name, item.text.complete.then_some(&item.text.preview))
    } else if named == Some(name) {
        name.to_owned()
    } else {
        name.chars().take(240).collect()
    })
}

pub fn status(item: &HistoryItem, active: bool) -> WorkStatus {
    if !active
        && item
            .work
            .as_ref()
            .is_some_and(|w| w.status == WorkStatus::Running)
    {
        return WorkStatus::Unconfirmed;
    }
    item.work
        .as_ref()
        .map(|w| w.status)
        .unwrap_or(if item.completed {
            WorkStatus::Unconfirmed
        } else {
            WorkStatus::Running
        })
}

fn describe(kind: ToolActionKind, running: bool, n: usize) -> String {
    let (active, finished, object) = match kind {
        Command => ("Running", "Ran", "command"),
        Read => ("Reading", "Read", "file"),
        List => ("Listing", "Listed", "folder"),
        Search => ("Searching", "Searched", "time"),
        Edit => ("Editing", "Edited", "file"),
        Create => ("Creating", "Created", "file"),
        Web => ("Searching", "Searched", "the web"),
        Mcp => ("Using", "Used", "tool"),
    };
    let verb = if running { active } else { finished };
    match kind {
        Command | Mcp if running && n == 1 => format!("{verb} a {object}"),
        Web if running || n == 1 => format!("{verb} the web"),
        Web => format!("{verb} the web {n} times"),
        Search if running => verb.into(),
        Search if n == 1 => format!("{verb} once"),
        _ => format!("{verb} {n} {object}{}", if n > 1 { "s" } else { "" }),
    }
}

/// What the calls did, and the outcomes that stand in small words after it.
pub fn summarize(
    items: &[&HistoryItem],
    result: impl Fn(&HistoryItem) -> WorkStatus,
) -> (String, Vec<String>) {
    let declined = items
        .iter()
        .all(|item| result(item) == WorkStatus::Declined);
    // New files among edited ones are edits too.
    let edited = items.iter().any(|item| family(item) == Edit);
    let mut names = HashMap::<bool, String>::new();
    let mut groups = Vec::<(ToolActionKind, bool, bool, usize)>::new();
    let mut paths = HashSet::new();
    let mut outcomes = Vec::<(WorkStatus, usize)>::new();
    for item in items {
        let kind = match family(item) {
            Create if edited => Edit,
            kind => kind,
        };
        let status = result(item);
        if status == WorkStatus::Unconfirmed && items.len() == 1 {
            let target = target(item).unwrap_or_else(|| "command".into());
            return (format!("Outcome unconfirmed · {target}"), Vec::new());
        }
        let running = status == WorkStatus::Running;
        if !running && status != WorkStatus::Succeeded {
            if let Some((_, count)) = outcomes.iter_mut().find(|(s, _)| *s == status) {
                *count += 1;
            } else {
                outcomes.push((status, 1));
            }
        }
        if status == WorkStatus::Declined && !declined {
            continue;
        }
        let action = item.work.as_ref().and_then(|w| w.action.as_ref());
        let page = kind == Read && action.is_some_and(|a| called::web_page(&a.target));
        let path = action
            .and_then(|a| a.path.as_deref())
            .filter(|p| !p.is_empty() && !p.contains("://"));
        if let Some(path) = path
            && !paths.insert((kind as u8, running, page, path))
        {
            continue;
        }
        let added = match (kind, &item.work) {
            (Read, _) if !page && path.is_none() => {
                action.map_or(1, |a| a.target.split(", ").count())
            }
            (Edit | Create, Some(work)) => work.change_count.max(1) as usize,
            _ => 1,
        };
        if matches!(kind, Edit | Create)
            && let Some(name) = edited_file(item)
        {
            names.insert(running, name);
        }
        if let Some((_, _, _, n)) = groups
            .iter_mut()
            .find(|(k, r, web, _)| *k == kind && *r == running && *web == page)
        {
            *n += added;
        } else {
            groups.push((kind, running, page, added));
        }
    }
    // Changed files tell the most, and what goes on now comes last.
    groups.sort_by_key(|(kind, running, _, _)| (*running, !matches!(kind, Edit | Create)));
    let mut text = groups
        .into_iter()
        .enumerate()
        .map(|(i, (kind, running, page, n))| {
            let name = names
                .get(&running)
                .filter(|_| n == 1 && matches!(kind, Edit | Create));
            let mut text = match name {
                Some(name) => {
                    let all = describe(kind, running, n);
                    format!("{} {name}", all.split(' ').next().unwrap_or_default())
                }
                None if page => describe(kind, running, n).replace("file", "web page"),
                None => describe(kind, running, n),
            };
            if declined {
                let end = text.find(' ').unwrap_or(text.len());
                text.replace_range(..end, &verb(kind, WorkStatus::Declined));
            }
            if i > 0 {
                text[..1].make_ascii_lowercase();
            }
            text
        })
        .collect::<Vec<_>>()
        .join(", ");
    let after = called::outcomes(&mut text, &outcomes, declined);
    (text, after)
}

/// The lines that the edits of a run changed. None when one of them is not
/// counted, because a part must not look like the whole.
pub fn changed_lines(calls: &[&HistoryItem]) -> Option<(u64, u64)> {
    let mut total = None;
    for work in calls.iter().filter_map(|call| call.work.as_ref()) {
        if work.change_count == 0 || work.status != WorkStatus::Succeeded {
            continue;
        }
        let lines = work.lines?;
        let (added, removed) = total.unwrap_or_default();
        total = Some((
            added + u64::from(lines.additions),
            removed + u64::from(lines.deletions),
        ));
    }
    total.filter(|total| *total != (0, 0))
}

/// The name of the one file that an edit is about.
fn edited_file(item: &HistoryItem) -> Option<String> {
    let work = item.work.as_ref()?;
    let action = work.action.as_ref();
    let path = action
        .and_then(|action| action.path.as_deref())
        .or_else(|| action.map(|action| action.target.as_str()))
        .filter(|path| !path.is_empty() && work.change_count <= 1)?;
    Some(names(path).0.to_owned())
}

/// A file's name and the folder it is in.
pub fn names(path: &str) -> (&str, &str) {
    path.rsplit_once(['/', '\\'])
        .map_or((path, ""), |(folder, name)| (name, folder))
}

pub fn activity(item: &HistoryItem) -> Option<String> {
    let action = item.work.as_ref()?.action.as_ref()?;
    let target = target(item).unwrap_or_default();
    let intent = action.intent.as_deref().filter(|i| *i != target);
    let label = [Some(target.as_str()), intent]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    (!label.is_empty()).then_some(label)
}

fn verb(kind: ToolActionKind, status: WorkStatus) -> String {
    let (active, done, base) = match kind {
        Command => ("Running", "Ran", "run"),
        Read => ("Reading", "Read", "read"),
        List => ("Listing", "Listed", "list"),
        Search | Web => ("Searching", "Searched", "search"),
        Edit => ("Editing", "Edited", "edit"),
        Create => ("Creating", "Created", "create"),
        Mcp => ("Using", "Used", "use"),
    };
    match status {
        WorkStatus::Running => active.into(),
        WorkStatus::Failed => format!("Tried to {base}"),
        WorkStatus::Declined => format!("Did not {base}"),
        WorkStatus::Unconfirmed => "Outcome unconfirmed".into(),
        _ => done.into(),
    }
}

/// The words of a call's own line: its verb and what it was made on. The
/// provider's description of a call stands without a verb.
pub fn line(item: &HistoryItem, status: WorkStatus) -> (Option<String>, String) {
    let work = item.work.as_ref();
    let action = work.and_then(|work| work.action.as_ref());
    if let Some(intent) = action
        .and_then(|action| action.intent.clone())
        .filter(|intent| !intent.is_empty())
    {
        return (None, intent);
    }
    let changes = work.map_or(0, |work| work.change_count);
    let target = if item.kind == ItemKind::FileChange && changes > 1 {
        format!("{changes} files")
    } else if tools::command(item) && action.is_none_or(|action| action.target.is_empty()) {
        "command".into()
    } else {
        target(item).unwrap_or_else(|| "tool".into())
    };
    (Some(verb(family(item), status)), target)
}

/// What a call came to: its outcome, its exit code and how long it took, each
/// with whether it tells of a failure.
pub fn ending(status: WorkStatus, action: Option<&ToolAction>) -> Vec<(String, bool)> {
    let running = status == WorkStatus::Running;
    let exit = action
        .filter(|_| !running)
        .and_then(|a| Some((a.kind, a.exit_code?)))
        // Only a command's own zero is news.
        .filter(|(kind, code)| *code != 0 || *kind == Command)
        .map(|(_, code)| code);
    let failed = exit.is_some_and(|code| code != 0);
    let word = match status {
        WorkStatus::Interrupted => Some("interrupted"),
        WorkStatus::Declined => Some("declined"),
        WorkStatus::Unconfirmed => Some("outcome unconfirmed"),
        // A failed tool may have no exit code that says so.
        WorkStatus::Failed if !failed => Some("failed"),
        WorkStatus::Running if action.is_some_and(|a| a.intent.is_some()) => Some("running"),
        _ => None,
    };
    let elapsed = action
        .filter(|_| !running)
        .and_then(|a| a.duration_ms)
        .map(|ms| {
            if ms < 1000 {
                format!("{ms}ms")
            } else if ms < 10000 {
                format!("{}.{:01}s", ms / 1000, ms % 1000 / 100)
            } else {
                duration(u64::from(ms / 1000))
            }
        });
    let word = word.map(|word| (word.to_owned(), status == WorkStatus::Failed));
    let exit = exit.map(|code| (format!("exit {code}"), failed));
    (word.into_iter().chain(exit))
        .chain(elapsed.map(|elapsed| (elapsed, false)))
        .collect()
}

/// "45s", "1m 4s", "2h 3m".
pub fn duration(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds / 60) % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_headings_distinguish_live_work_from_past_work() {
        assert_eq!(describe(Command, true, 1), "Running a command");
        assert_eq!(describe(Command, false, 2), "Ran 2 commands");
        assert_eq!(describe(Read, true, 1), "Reading 1 file");
    }

    #[test]
    fn a_call_tells_a_failure_once_and_a_plain_success_only_its_time() {
        let action = |exit: Option<i32>| ToolAction {
            kind: Command,
            target: "ls".into(),
            intent: None,
            path: None,
            exit_code: exit,
            duration_ms: Some(1_250),
        };
        let time = ("1.2s".to_owned(), false);
        assert_eq!(
            ending(WorkStatus::Failed, Some(&action(Some(2)))),
            [("exit 2".to_owned(), true), time.clone()]
        );
        assert_eq!(
            ending(WorkStatus::Failed, Some(&action(None))),
            [("failed".to_owned(), true), time.clone()]
        );
        let mut read = action(Some(0));
        read.kind = Read;
        assert_eq!(ending(WorkStatus::Succeeded, Some(&read)), [time]);
    }
}
