//! One-way import of JSON.stringify({...localStorage}) supplied by the caller.
//! No webview access, data directory discovery, command dispatch or source writes.
use super::{
    Attempt, Command, Draft, DraftStore, Entry, LOCAL, ReviewComment, SkillSelection, Submission,
    error, target,
};
use rusqlite::params;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
mod fork;
mod preferences;
mod profile;
#[cfg(feature = "acceptance")]
mod rehearsal;
mod storage;
#[cfg(test)]
mod tests;
use storage::{MAX_ROWS, records, scoped, storage};

#[derive(Default)]
struct Export {
    draft: Draft,
    pending: Vec<Pending>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pending {
    command_id: String,
    command: Command,
    mode: String,
    text: String,
    draft_text: Option<String>,
    attachment_ids: Vec<String>,
    consume_ids: Option<Vec<String>>,
    skill_names: Option<Vec<String>>,
    steer_turn_id: Option<String>,
    #[serde(default)]
    via_alternate: bool,
    #[serde(default)]
    restored_refused: bool,
}

impl Export {
    fn restore(mut self, key: &str) -> Result<Entry, String> {
        let mut attempts: Vec<Attempt> = Vec::new();
        let mut modes = BTreeSet::new();
        for pending in self.pending {
            let sent = Submission::inspect(key, &pending.command)?;
            let ids = pending.attachment_ids;
            if !modes.insert(sent.mode)
                || pending.command_id != pending.command.id()
                || pending.command_id.contains('\0')
                || sent.files.iter().chain(&ids).any(|s| s.contains('\0'))
                || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
                || sent.files.iter().collect::<BTreeSet<_>>().len() != sent.files.len()
                || (!ids.is_empty()
                    && !self.draft.attachment_ids.is_empty()
                    && self.draft.attachment_ids != ids)
                || sent.skills.iter().any(|s| !valid_skill(s))
                || pending.text != sent.text
                || pending.mode != sent.mode
                || pending.steer_turn_id.as_deref() != sent.turn
                || ids.len() != sent.files.len()
                || ids.iter().any(String::is_empty)
                || pending.consume_ids.as_ref() != (!ids.is_empty()).then_some(&ids)
                || (pending.restored_refused && ids.is_empty())
                || !pending
                    .skill_names
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .eq(sent.skills.iter().map(|s| &s.name))
            {
                return Err("Invalid beta composer delivery record.".into());
            }
            if !ids.is_empty() {
                // The client and host file IDs can differ. Keep the former as
                // a reminder even when the latter were definitively refused.
                self.draft.attachment_ids.clone_from(&ids);
            }
            if pending.restored_refused {
                continue;
            }
            let mut original = Draft {
                text: pending.draft_text.unwrap_or_else(|| pending.text.clone()),
                skills: sent.skills.to_vec(),
                comments: self.draft.comments.clone(),
                attachment_ids: ids,
            };
            // A remote draft may have been edited since submission. Its newer
            // comments must not be consumed by a receipt for the old snapshot.
            if original.outgoing_text() != pending.text {
                original.comments.clear();
                original.text = pending.text;
            }
            attempts.push(Attempt {
                command: pending.command,
                observed: None,
                sent: original,
                alternate: pending.via_alternate,
                correction: false,
                check_only: false,
            });
        }
        Ok(Entry {
            draft: self.draft,
            attempts,
        })
    }
}

fn skill(value: Value) -> Option<SkillSelection> {
    value.get("userInvocationOnly")?.as_bool()?;
    let skill: SkillSelection = serde_json::from_value(value).ok()?;
    valid_skill(&skill).then_some(skill)
}

fn valid_skill(skill: &SkillSelection) -> bool {
    !skill.name.is_empty()
        && !skill.provider_instance.is_empty()
        && !skill.workspace.is_empty()
        && skill.path.as_deref() != Some("")
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn valid_diff(diff: &str) -> bool {
    let Some((header, lines)) = diff.split_once(" @@\n") else {
        return false;
    };
    let Some((old, new)) = header.strip_prefix("@@ -").and_then(|h| h.split_once(" +")) else {
        return false;
    };
    [old, new].iter().all(|r| {
        r.split_once(',')
            .is_some_and(|(a, b)| digits(a) && digits(b))
    }) && lines.starts_with([' ', '+', '-'])
}

fn comment(value: Value) -> Option<ReviewComment> {
    let reply = value.get("quote").is_some();
    let item: ReviewComment = serde_json::from_value(value).ok()?;
    if reply != matches!(&item, ReviewComment::Reply { .. }) {
        return None;
    }
    let valid = match &item {
        ReviewComment::Reply { quote, comment } => {
            !quote.trim().is_empty()
                && quote.encode_utf16().count() <= 32000
                && comment.encode_utf16().count() <= 16000
        }
        ReviewComment::Diff {
            path,
            layer,
            section_index,
            label,
            diff,
            comment,
        } => {
            !path.contains(['\r', '\n', '\0'])
                && path.encode_utf16().count() <= 2048
                && !path.split('/').any(|p| matches!(p, "" | "." | ".."))
                && matches!(
                    layer.as_str(),
                    "staged" | "unstaged" | "untracked" | "conflict"
                )
                && *section_index <= 9_007_199_254_740_991
                && label.splitn(2, '–').all(|n| {
                    let n = n.strip_prefix(['+', '−']).unwrap_or(n);
                    digits(n) && n.len() <= 16 && !n.starts_with('0')
                })
                && !comment.trim().is_empty()
                && comment.encode_utf16().count() <= 16000
                && diff.encode_utf16().count() <= 32000
                && valid_diff(diff)
        }
    };
    valid.then_some(item)
}

fn checked_target(key: &str) -> Result<String, String> {
    let [kind, id] = target(key)?;
    if id.contains('\0') || (kind == "draft" && id != "new") {
        return Err("Invalid beta composer target.".into());
    }
    Ok(kind)
}

impl DraftStore {
    /// Local-only import. No remote grant can be established by an export.
    #[cfg(test)]
    pub fn import_beta(&self, json: &str) -> Result<usize, String> {
        self.import_beta_for_grants(json, &[])
    }

    /// Only pass live account/host/device/grant tuples verified independently
    /// of the export. A missing grant defers the entire batch. This archive
    /// never populates the live remote command store or dispatches an intent.
    /// Count new composer targets and fork tickets. Existing native drafts
    /// and cleared rows always win, including their pending identities.
    #[cfg(test)]
    pub fn import_beta_for_grants(&self, json: &str, grants: &[&str]) -> Result<usize, String> {
        let items = storage(json)?;
        let tx = self.transaction()?;
        if profile::has_receipt(&tx)? {
            return Err("Use the original versioned profile export for this destination.".into());
        }
        let count = Self::write_beta(&tx, items, grants)?;
        tx.commit().map_err(error)?;
        Ok(count)
    }

    fn write_beta(
        tx: &rusqlite::Transaction<'_>,
        items: storage::Items,
        grants: &[&str],
    ) -> Result<usize, String> {
        let mut exports: BTreeMap<(String, String), Export> = BTreeMap::new();
        let mut tickets = Vec::new();
        let mut identities = BTreeSet::new();
        for (raw, value) in items {
            let Some((scope, key)) = scoped(&raw, grants)? else {
                continue;
            };
            if key == "composerDrafts.v1" {
                for (name, text) in storage(&value)? {
                    checked_target(&name)?;
                    if !text.is_empty() {
                        let draft = &mut exports.entry((scope.clone(), name)).or_default().draft;
                        if draft.text.is_empty() {
                            draft.text = text;
                        }
                    }
                    if exports.len() > MAX_ROWS {
                        return Err("Too many beta drafts.".into());
                    }
                }
                continue;
            }
            if !key.starts_with("composer") && !key.starts_with("fork.") {
                continue;
            }
            let (field, name) = key.split_once(':').ok_or("Missing beta storage target.")?;
            if field == "fork.v1" && scope != LOCAL {
                let ticket = fork::Ticket::parse(name, &value)?;
                if !identities.insert((scope.clone(), ticket.intent_id.clone())) {
                    return Err("Duplicate beta command identity.".into());
                }
                tickets.push((scope, name.to_owned(), ticket));
                continue;
            }
            let kind = checked_target(name)?;
            let address = (scope, name.to_owned());
            match field {
                "composerDraft.v2" => {
                    if !value.is_empty() {
                        exports.entry(address).or_default().draft.text = value;
                    }
                }
                "composerSkills.v1" => {
                    exports.entry(address).or_default().draft.skills = records(&value)?
                        .into_iter()
                        .map(|v| skill(v).ok_or("Invalid beta Skill."))
                        .collect::<Result<_, _>>()?;
                }
                "composerReviewComments.v1" if kind == "session" => {
                    exports.entry(address).or_default().draft.comments = records(&value)?
                        .into_iter()
                        .map(|v| comment(v).ok_or("Invalid beta review comment."))
                        .collect::<Result<_, _>>()?;
                }
                "composerPending.v1" => {
                    let pending = records::<Pending>(&value)?;
                    if pending.len() > 3
                        || pending
                            .iter()
                            .any(|p| !identities.insert((address.0.clone(), p.command_id.clone())))
                    {
                        return Err("Duplicate or excessive beta deliveries.".into());
                    }
                    exports.entry(address).or_default().pending = pending;
                }
                _ => return Err("Unsupported beta composer record or version.".into()),
            }
            if exports.len() > MAX_ROWS {
                return Err("Too many beta drafts.".into());
            }
        }
        let mut count = 0;
        for (scope, point, ticket) in tickets {
            count += ticket.store(tx, &scope, &point)?;
        }
        for ((scope, key), export) in exports {
            let entry = export.restore(&key)?;
            count += tx
                .execute(
                    "INSERT INTO composer(scope,target,draft,attempts) VALUES(?,?,?,?)
                 ON CONFLICT(scope,target) DO NOTHING",
                    params![
                        scope,
                        key,
                        serde_json::to_string(&entry.draft).map_err(error)?,
                        serde_json::to_string(&entry.attempts).map_err(error)?
                    ],
                )
                .map_err(error)?;
        }
        Ok(count)
    }
}
