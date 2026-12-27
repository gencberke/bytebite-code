# Import external Sessions

Status: agreed

## Purpose

[GEN-79](https://linear.app/gencberke/issue/GEN-79) covers local Codex and
Claude Code conversations (O23). Exclude child-agent transcripts. This is separate from [searching saved
Sessions](session-search.md). Other providers stay outside this milestone.

## Discovery and identity

An explicit import action for a Project and provider profile can discover
recent transcripts. Do no work on launch, search or composer input. The
adapter's effective configuration home is authoritative. Consider only
regular nonredirected Codex `sessions/YYYY/MM/DD/rollout-*.jsonl` or Claude
`projects/<folder>/<id>.jsonl` files, touched in the last 30 days. Do not
traverse arbitrary working directories supplied in history. Resolve a match
against the selected canonical workspace, including its actual checkout.
Skip an entry with an unrepresentable name without hiding readable siblings.
On Windows, accept an equivalent verbatim disk path only after checking the
selected workspace. Keep an external checkout externally owned.

Use provider family, resolved configuration home and native conversation
ID as identity, including archived Sessions. A stale profile, moved folder,
foreign checkout, conflicting IDs, missing native reference or unreadable
history cannot silently start another conversation. Never guess a Codex ID
from its filename. Validate a Claude UUID against its filename. Skip
incompatible or changed sources and report counts. Do not expose raw paths
or history through error logs. Duplicate files must not multiply Sessions.

## Reading one transcript

The adapter reads an already opened source. Treat it as untrusted local
data. Keep user and assistant text in source order with provider timestamps
or the file modification time. Exclude tool payloads, images, hidden
reasoning, system messages and Claude sidechain, meta and compact-summary
records. Retain a Claude rename ahead of an AI title. Ignore synthetic model
names. Prefer Codex user events to duplicate response messages within a
Turn. Separate identical prompts in later Turns remain distinct. Require a
user message. Never follow a path in a history-base record.

Keep the first request and the most recent messages up to 200 in total.
Return the omitted count. Reject malformed, ambiguous or over-budget input
as a whole. Enforce the reference's 100,000 records, 4 GiB streamed input
and 32 MiB extracted history ceilings. The initial reader also rejects a
single record above 32 MiB and inherited rollouts requiring another file.
A refused read has no side effects and no partial continuation.

## Read-only preview

Pin the Project and configuration directory before discovery. For named
profiles, check the saved directory before resolving the adapter home and
again before publishing results. Reject a redirected profile. Match Codex
workspaces from session metadata or turn context. Recheck each file after
reading it. Return only the native ID, a short title, modification time,
retained and omitted counts, plus aggregate skips and duplicates.

Allow at most 20,000 directory listings and transcript metadata lookups
and retain the newest 5,000 candidates. Probe at most 1 MiB and 1,000
records per file, with 64 MiB and 100,000 records across probes. Fully
decode at most 100 matching files and 4 GiB across them. Skip a file too
large for the remaining budget and continue with smaller files. Mark
incomplete scans as partial. The eight-second deadline is cooperative
and cannot interrupt a blocked filesystem call.

## Admission and recovery

Use **Import session** below the composer for the selected Project. Check
configured Codex and Claude profiles one at a time, independently of the
composer selection. Show matches as they arrive, newest first, with the
source on each row. Keep readable results when another profile fails.
Refresh clears the selection and starts a new review. Review one
conversation at a time. Show the source, destination, summary and
omissions before importing. Start with nothing selected. Bind confirmation
to the reviewed profile, Project and source revisions. A change requires
fresh review, including when a selected conversation disappears.
Recheck the profile, workspace, identity,
freshness and duplicate state at admission. Save the receipt, native
reference, binding and settled local messages in one transaction. An import
must not run a provider, replay messages, queue work, generate titles or
create a restart offer. No writing to the external transcript. On failure
preserve both histories. A repeated command resolves the original receipt.

The first explicit follow-up uses [Session continuation](session-continuation.md)
with the same native reference and an available model. Never fall back to
a fresh conversation.

### Continuation and export

The owner chose same-conversation continuation with a read-only fallback
on December 22. An unconfirmed import carries its original ID separately.
Start no automatic work from it. For Codex, require a settled transcript,
an unambiguous complete scan, an available model and a new check of the
reviewed source before sending. Require the resumed native ID, original
file and idle status before handing over a prompt. Keep the client closed
elsewhere. The two programs do not share an exclusive lock. Claude's
current adapter cannot establish identity before the first prompt, so
Claude imports remain readable only.

Session details offers **Export session** for an idle Codex or Claude
conversation with a native UUID. Copy the CLI resume command for use
after quitting ByteBite. On macOS a subshell sets the working folder and
provider home for that command alone. Require absolute paths with only
letters, marks, numbers, spaces and simple path punctuation. Quote both
paths and stop if either directory is missing. Otherwise offer the bare
command and separately copyable paths, warning on an unknown home. The
command and paths stay out of view and show only if copying fails. This
does not write provider files.

### Check for terminal messages (GEN-396)

Under **Export session**, **Check for new messages** reads the original
profile for this project, only when pressed. No timer, check on return or
provider request (owner, 2026-12-27). Only use one client at a time. The
row is absent while a runtime is attached, which must close first.

Match the original provider, home, workspace and native conversation.
Compare saved user and assistant texts and roles in order, ignoring only
outer whitespace as the transcript decoder does. Only append
new turns starting with a user message and ending with an assistant reply.
Codex must report a settled transcript. Claude must report an explicit
`end_turn` and its imports stay read-only.
Treat duplicates of the target, partial scans, omitted messages, active
work and different prefixes as refusals. Keep the same Session, original
items and settings. Commit the new items and source revision together.
A repeat check adds nothing. Worktrees, forks and delegated sessions are
excluded. This check never sends ByteBite messages to a transcript.

## Acceptance

Verify restart, duplicate imports, archive, refusal,
provider failure and one follow-up using disposable histories and scripted
peers. Refuse detected conflicts and keep the imported history readable. See the
[selection and continuation decision](https://linear.app/gencberke/issue/GEN-346).

## Reference

T3 Code `bbdc7dca`, `apps/server/src/project/AgentSessionScanner.ts`,
`AgentSessionJson.ts`, `AgentSessionImporter.ts` and
`apps/web/src/components/onboarding/WelcomePage.tsx`. T3 imports recent
threads grouped by project. [GEN-351](https://linear.app/gencberke/issue/GEN-351)
settled the layout and entry point. The input-only reader remains
independent of the choice of entry point and provider access.
