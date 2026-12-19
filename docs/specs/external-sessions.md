# Import external Sessions

Status: draft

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
Keep an external checkout externally owned.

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

## Admission and recovery

Proposed integration for review. Show the source, destination, summary and
omissions before importing. Recheck the profile, workspace, identity,
freshness and duplicate state at admission. Save the receipt, native
reference, binding and settled local messages in one transaction. An import
must not run a provider, replay messages, queue work, generate titles or
create a restart offer. No writing to the external transcript. On failure
preserve both histories. A repeated command resolves the original receipt.

The first explicit follow-up uses [Session continuation](session-continuation.md)
with the same native reference and an available model. Never fall back to
a fresh conversation.

## Acceptance

Verify restart, duplicate imports, archive, refusal,
provider failure and one follow-up using disposable histories and scripted
peers. Confirm how to handle a conversation still open or changed in its
original client before enabling writes. The recommendation is to refuse
continuation on a detected conflict, keeping the import readable.

## Reference

T3 Code `bbdc7dca`, `apps/server/src/project/AgentSessionScanner.ts`,
`AgentSessionJson.ts`, `AgentSessionImporter.ts` and
`apps/web/src/components/onboarding/WelcomePage.tsx`. T3 imports recent
threads grouped by project. The proposed source review and conflict
handling above require confirmation. The input-only reader remains
independent of the choice of entry point and provider access.
