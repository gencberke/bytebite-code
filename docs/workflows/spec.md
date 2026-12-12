# Spec

Use for an intended behavior change or a review of an existing domain.
The [index](../specs/README.md#index) groups related contracts by user goal.

## Choose the owner

1. Confirm scope against the [roadmap](../roadmap.md), [inventory](../reference/t3code-inventory.md)
   and [decisions](../decisions.md). Cover Keep and retained parts of Partial
   rows. Mention excluded behavior only to explain the boundary.
2. Prefer the existing domain. Use at most two primary permanent references
   per feature, one for behavior and one for design when visible. Link to a
   shared rule wherever it is consumed. A new spec needs a distinct lifecycle,
   consumer contract or failure boundary that can be verified independently.
   For example, current Git status and a Turn's before/after comparison answer
   different questions. Never split by implementation layer or conversation.
3. Consult the [reference workflow](reference-port.md), findings and applicable
   [architecture](../architecture.md). Use T3 Code for unspecified in-scope
   behavior (D-50). Record the revision and paths. Ask with a recommendation
   when departing from it, when it has no answer or a provider cannot comply.
   Keep those choices explicitly provisional.

## Describe the contract

Use the [template](../specs/README.md#template). Describe the user or consumer
path, state transitions, checkable invariants and recovery from relevant
failures. Name a normal outcome and a failure that would disprove the rule.
Use plain domain language. Keep implementation order in the plan. Link a new
spec once as a single bullet under the appropriate index group.

Use [decision status](../specs/README.md#decision-status) only in the spec.
Start with `draft`. Mark `agreed` when D-50 or explicit decisions settle the
scope. Keep proposals separate. Raise unresolved choices on the issue and
record durable owner answers in [decisions](../decisions.md). A draft can
include settled behavior. A passing test cannot settle a product question.

## Check for drift

With every affected change and before milestone acceptance, the completion
owner checks the changed rule against the latest decision, its real entry
point, a failure or recovery path, and the acceptance scenario. Trace callers
through links, including other providers and the approved design where relevant.
Compare the exact build under review. For recovery or automatic work include
[provider attempts](../testing.md#subscription-usage).

- If wording is stale, fix the owning section and replace copied rules with links.
- If code differs from agreed behavior, preserve the contract and report the
  defect. Do not rewrite acceptance to fit the implementation.
- If evidence is missing, record the gap on the issue. Do not infer coverage
  from the decision status. Use the existing Docs line to name the section
  changed or explain why the contract still holds.

Run `pnpm docs:check` for structure and navigation. It cannot decide whether
the implementation behaves correctly. Follow [maintenance](documentation.md)
when moving a contract, preserving prior invariants, links and acceptance cases.
