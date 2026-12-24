# Documentation maintenance

Use while finishing an authorized change or reorganizing docs. Read-only
conversations/reviews do not automatically create notes or update status.

## During a change

- Apply the [spec drift check](spec.md#check-for-drift) to affected behavior.
- Use the [map](../README.md) to find each affected fact's owner. Update agreed
  behavior with implementation; distinguish stale wording, code defects, missing
  evidence and unresolved decisions. Never turn code or a review suggestion into
  an approved requirement. Record proposals as draft.
- Use a [plan](../plans/README.md) for significant dependencies, risk or
  handoffs. Keep progress and decisions still needed on the issue.

## Close or hand off

Review the diff for changed facts, scope and lost obligations. Run the
[commit checks](../working-agreement.md#git). Finish [tracked work](tracking.md#working-an-issue)
with links to evidence and remaining gaps. Local artifacts may need transfer
or a rerun. For planned work keep the [review record](../plans/README.md#implementation-review)
current, including open findings and review identity.

Before retirement, transfer surviving contracts into current specs and
residual work to its issues. Preserve failed attempts, observations and
acceptance limits. Archive original assignments with a dated notice, original
paths and successors. Search scripts and docs for inbound links, update
navigation and run `pnpm docs:check`. Keep frozen snapshots intact.

## Which document to update

Use the [ownership table](../README.md#one-home-per-fact). Change only the
home of the fact and links that would now mislead. A new installation or
support step belongs in the [public guide](../../README.md). Contributor
instructions belong in [Contributing](../../CONTRIBUTING.md). Update status
only when the project overview changes. If no durable fact changed, no doc
edit is needed.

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
