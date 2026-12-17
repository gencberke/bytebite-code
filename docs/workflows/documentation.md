# Documentation maintenance

Use while finishing an authorized change or reorganizing docs. Read-only
conversations/reviews do not automatically create notes or update status.

## During a change

- Apply the [spec drift check](spec.md#check-for-drift) to affected behavior.
- Use the [map](../README.md) to find each affected fact's owner. Update agreed
  behavior with implementation; distinguish stale wording, code defects, missing
  evidence and unresolved decisions. Never turn code or a review suggestion into
  an approved requirement. Record proposals as draft.
- Keep one plan for substantial work, none for a routine edit. Ownership and
  handoffs follow the [working agreement](../working-agreement.md#feature-ownership-and-handoffs).
- Task state belongs in the Linear issue ([tracking](tracking.md)): writers,
  next step, blockers and owner decisions. Keep [status](../status.md) a short
  starting point; do not accumulate a second backlog, task list or operating
  manual in repo docs.

## Close or hand off

A routine change with no plan needs only step 5; how the issue and the commit
end is in [tracking](tracking.md#working-an-issue), not here. Steps 1 to 4 are
for planned, substantial work.

1. Review the diff for changed rules, accidental scope and lost obligations.
   Keep each finding's issue open until verified: a source fix needs
   verification; closure needs relevant build/results. Keep visual and owner acceptance separate.
   Update the plan's [implementation review record](../plans/README.md#implementation-review)
   from evidence; mark it `review required` if reviewed code or relevant dependencies
   changed. Preserve prior review identity and open findings, including after fixes.
2. Record outcomes and limits in the plan's review record. The check result
   files hold commands and source identity; do not copy them. Ignored artifacts
   may need transfer or rerun elsewhere; their absence is never a fresh pass.
3. When a package closes, transfer durable facts and residuals to their owners.
   Archive its assignment/evidence with original context, a non-authorizing notice
   and successor links. Preserve observations, failed attempts and acceptance
   obligations; append dated corrections rather than rewriting history.
   Carry surviving invariants/acceptance into current specs before retiring a spec.
4. Update navigation with relative Markdown links. Archived paths may retain
   explicitly marked original context; upstream snapshots stay unchanged.
5. When moving a plan, search for its old path in scripts and active docs.
   Keep the historical body intact, update inbound links and check that the
   current owner of any surviving contract is reachable from the map.
   Run `pnpm docs:check` and whitespace checks. The [commit check](../working-agreement.md#git) still applies before committing. If tooling changed, check syntax,
   focused lint/format and meaningful positive/negative cases. Product changes
   also need the checks selected by [testing](../testing.md); docs alone need no
   native/provider run.
6. Finish tracked work as [tracking](tracking.md#working-an-issue) step 3
   says. A small change without an issue records its checks in the commit.
   Touch status only if where things stand changed. A plan's `Status:` owns
   its lifecycle. Update the [plan index](../plans/README.md) when its purpose,
   path or tracking link changes.

## Which document to update

| The change | Update |
| --- | --- |
| Behavior the user can see or rely on | The domain [spec](../specs/README.md); the [glossary](../glossary.md) for a new term |
| A boundary, dependency or structure | [Architecture](../architecture.md), including its planned structure changes table |
| A visible surface | [Surfaces](../design/surfaces.md) for the decision, the [checkpoint](../design/ui-implementation-checkpoint.md) for the surface's pinned revision and state, [engine needs](../design/engine-needs.md) for what the design still lacks |
| A shared control, state, motion or surface rule, token or recipe | The [style guide](../design/STYLEGUIDE.md); the `components/ui/controls` fixture for a new control |
| A product or design choice by the owner | [Decisions](../decisions.md), dated |
| A command, check or runner | [Testing](../testing.md) or the [native guide](../testing-native.md); the command table in the [map](../README.md) |
| What a feature was observed to do | The Linear issue: its status block and evidence comment (D-49). The [journey record](../journeys.md) is closed history |
| Scope or delivery order | [Roadmap](../roadmap.md) |
| Where the project stands for a newcomer | [Status](../status.md), only when that picture changed |
| Anything about a task: state, owner, next step | The Linear issue, never a repo document |

A change that touches none of these needs no document.

## Continuation check

After material reorganization, give a fresh read-only agent the repo path and a
realistic continuation task, without this chat, vault, transcripts or other
reports. It follows AGENTS and task links and identifies current work, ownership,
scope gates, evidence, decisions and the safe next action. Fix misleading paths;
repeat only the failed part. This tests repo comprehension, not actual harness
startup configuration or application behavior.

`pnpm docs:check` validates owned navigation/anchors, reachability, the Claude
import, plan lifecycle, unique spec index entries, decision status, nonempty
purpose and acceptance sections, and word budgets on `AGENTS.md`,
`docs/working-agreement.md`, `docs/workflows/tracking.md` and `docs/testing.md`.
Historical bodies and frozen upstream copies are excluded; artifact availability
is informational. Semantic/code agreement and runtime/visual acceptance still
require their own evidence.
