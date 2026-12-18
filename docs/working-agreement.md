# Working agreement

Read the relevant section when coordinating substantial/cross-layer work,
delegating, handing off, or resolving an owner choice. Everyday scope, reporting
and evidence rules are in [AGENTS](../AGENTS.md); the [Git rules](#git) are here.

## Owner decisions and agent decisions

Ask when a choice changes product outcome, scope, acceptance, authority, an
unsettled visual choice, or a dependency with material cost/licensing/weight.
Decide routine structure, names, work order, consistency fixes and risk-based
test selection within existing rules; small standard dev dependencies already
implied by the task need no extra decision. State consequential assumptions.
Binding decision entries require owner agreement; mark unsettled choices proposed.

Unspecified behavior is not an owner question by default (D-50). Read how T3 Code
behaves in `../t3code`, write that into the spec and build it. Ask the owner only
when you would depart from T3 Code, when it has no answer, or when a provider
cannot do it. Appearance is never taken from T3 Code: the approved design decides.
Scope is not behavior: what the inventory or a decision puts outside the milestone
stays the owner's to bring in. A missing design state is not a stop either: build
it as a pending composite and list it for the owner ([UI parity](workflows/ui-parity.md)).

For substantial work, first state the goal, key unknowns and done criteria.
Give one recommended option and its reason; use a comparison table when useful.
Surface related decisions together, with the most consequential first.
Resolve what the repo already answers. Separate facts, inferences and unknowns.

## Owning the outcome

Match initiative to the request. For a specific fix, follow the cause across
affected callers and keep the change focused. For a broad improvement goal,
the lead owns discovery, prioritization, delivery and verification across
that goal. Explicit limits such as “only these two fixes” still bind.

For broad work, walk the journey as a user before choosing the first batch. Compare it
with related issues, including deferred discussions and child issues.
Look for omitted surfaces, shared causes and decisions that will block
later work. Bring those decisions forward while the owner is available.

Use small batches to test the plan. When evidence changes, reorder work,
add useful in-scope fixes or drop ineffective approaches. Prioritize harm,
frequency and likely benefit against cost and risk. If blocked, pursue
independent work toward the same goal. Apply the [decision rules](#owner-decisions-and-agent-decisions)
before crossing a product or permission boundary.

Before declaring success, compare the assembled experience with the
original goal, including gaps the initial list missed. Continue while a
worthwhile, authorized next step fits the budget. Stop when the goal is
verified, a limit is reached or no such step remains. State any shortfall
and why work stopped. Use the existing plan or issue where applicable.

## Reporting

Keep the whole conversation easy to follow, including ordinary daytime work.
Group related tasks by the outcome the owner can see. For a plan, lead with
what will improve. For progress, report what changed or what affects the plan.
Resolve routine dependencies and disagreements between workers internally.
Raise material risks promptly, with a recommendation and the consequence
of each real choice. Keep technical evidence in its usual home and give
details when asked.

For UI, show design and app captures in the same state. Point out usability
or accessibility problems and recommend a remedy.

### The lead session

The session the owner talks to is the lead. It does the work and reports the
outcome. When [delegating](#when-to-delegate), it gives each worker a
[full brief](#parallel-sessions), reads the reports and checks the decisive
evidence itself. The owner gets one report from the lead.

### The owner brief

The brief can be the entire report. A small fix can take one sentence.
For larger work aim for ten lines in the owner's language. Cover the
applicable points below once. Name work by what it does for the user.
Keep issue numbers as optional references and leave logs, commit IDs,
paths and test names in the issue unless requested.

- **Done:** what the user can now do, or what is now true. Outcomes, not activity.
- **Waiting for you:** what to try in the app or decide, most important first.
- **Not done or not verified:** the gaps, stated plainly.
- **Next:** what happens next without being asked, or the one question.

For a brief of the whole project, read Linear instead of memory: what waits In
Review for the owner with its "what to try" line, what is in progress, what
finished since the last brief, what is stopped on a decision, and the two or
three tasks that could start now.

### Preparing a Night Shift

When asked to prepare unattended work, stay read-only until the owner
starts the run. Use any supplied run brief. The name alone
grants no permissions. Reuse answers already given for this run.

1. [Plan for the full goal](#owning-the-outcome). Check the
   [handoff](workflows/tracking.md#resuming-work), actual build, resources
   and unattended checks. Reserve time for discovery, fixes and verification.
2. Show one short proposal in the owner's language. **What can I try in
   the morning, and where? What must wait? What decision changes the plan?**
   Recommend a course and explain its effect. Group related issues by
   outcome. If installation is outside scope, say what remains in the
   current app and what will be available only as a candidate.
3. Settle open choices before departure or exclude the affected work and
   its dependents. Confirm only missing [authority](workflows/tracking.md#authority)
   needed for the outcome. Once started, adapt within the authorized goal
   and limits. Use the [owner brief](#the-owner-brief) at handoff.

## Roles and delegation

[D-81](decisions.md#d-81-delegate-in-small-batches-and-review-the-whole-experience).
The lead may organize work within the owner's request without asking for each
assignment. Existing harness limits and permissions for external actions,
live models, visible runs, packaging and Git still apply. The lead keeps one
completion owner and a single report for the owner.

| Responsibility | Accountable for |
| --- | --- |
| Product owner | Scope, product tradeoffs, visual direction and acceptance |
| Lead | [End-to-end delivery](#owning-the-outcome), dependencies, shared contracts and decisive evidence |
| [Product Design](workflows/ui-review.md#product-design) | The whole journey, interaction model, accessibility and visual coherence |
| Engine | Domain behavior, storage, protocol and recovery |
| UI | Components, state mapping, keyboard and pointer interaction |
| Integration | The assembled flow at a known revision across all affected layers |
| [QA](testing.md#quality-assurance) | Reproducing failures, regressions, resource costs and unnecessary provider work |

### Model and reasoning effort by role

For Codex, use the following defaults whenever delegating, including during
a Night Shift. The owner selects the Lead's model and effort in the active
session (Flex). The product owner is the user. Blank Claude Code cells leave
that harness unconfigured.

| Role | Codex model | Codex effort | Claude Code model | Claude Code effort |
| --- | --- | --- | --- | --- |
| Lead | Flex | Flex | | |
| Product Design | `gpt-6.3-astra` | high | | |
| Engine | `gpt-6.2-sol` | high | | |
| UI | `gpt-6.3-astra` | medium | | |
| Integration | `gpt-6.2-sol` | high | | |
| QA | `gpt-6.3-astra` | high | | |

### When to delegate

Work solo by default. Roles describe responsibilities one agent can cover.
Unless the owner requests delegation or an independent check is required,
first identify a distinct task that can run alongside your own work and
whose benefit outweighs the extra context and coordination. Otherwise do it
yourself. Give writers distinct paths. Reuse an available agent for related
follow-ups when independence allows. Start another round only for new evidence,
changed inputs or an unresolved risk. Respect the available budget.

Use independent design evaluation for major redesigns and new surfaces or
composites. Critical reliability changes such as potential data loss, duplicate
provider work or broken recovery need independent QA. A milestone audit
needs both. An independent evaluator did not implement the affected change.
If unavailable, report the missing check and continue unblocked work.
A second set of eyes does not grant product or release approval.

## Feature ownership and handoffs

Use the [roles above](#roles-and-delegation). Technical and design boundaries apply even in a single session (D-36).

1. Define the shared user outcome and relevant success/loading/error/cancel states
   from the spec and approved design. A substantial package has one active plan.
2. Name one completion owner in the issue or the plan, normally the implementer in a
   solo task. Assign paths and a shared-contract writer. Explicitly transfer paths
   between concurrent writers before crossing ownership; model swaps alone change
   neither scope nor responsibility. Routine solo work needs no extra agent/plan.
3. Agree the engine–UI seam early. Update its docs/generated types and notify known
   collaborators before dependent work continues; the recipient checks the change.
   Different worktrees do not synchronize themselves. If direct communication is
   unavailable, record the handoff in the [issue](workflows/tracking.md#resuming-work)
   with the repo revision and keep the dependent step pending until read;
   do not assume delivery or make the owner relay technical details.
4. Hand off paths, exact revision/working-tree snapshot, ready behavior, checks and
   evidence, contract deviations, gaps and next action. A solo task uses its normal
   closeout, not an artificial handoff between roles.
5. The completion owner assembles the feature and verifies its affected flow under
   [testing](testing.md) and applicable [parity](workflows/ui-parity.md). Separate
   slice passes or moving missing UI work into a new issue cannot close the feature.
   Record behavior, visual comparison and owner acceptance separately; additional
   scope still needs the owner's instruction.

## Parallel sessions

Shared files have one writer at a time. Record taking/releasing ownership in
an issue comment or the plan and notify known collaborators. Stale
assignments are not current ownership; an issue is coordination, not a
filesystem lock. A plan that names another session as its owner or completion
owner describes when it was written: whoever the owner asked to do the work now
owns its completion, and corrects that line.

Substantial parallel code work uses separate issue branches, in worktrees when
sessions run at the same time. The completion owner arranges transfer and
integration within current authority and removes each worktree once its branch
is merged; record any worktree in the issue while it exists. A solo feature
needs no worktree split.

On one machine, the lead schedules builds and tests serially across
worktrees, including overnight. Workers can investigate and edit in parallel.
Assign one runner for shared checks on the assembled change.

Give each worker a self-contained brief with the user goal, their part in
it, context, write boundaries, done criteria and checks. For broad work ask
specialists to find what the plan missed, including risks in unchanged areas.
Workers investigate related risks, fix what their brief permits and report
evidence, gaps and recommendations. The lead acts on cross-role findings
and checks the decisive evidence on the assembled result.

## Git

`main` is the shared daily checkout. Use `git worktree list` to find concurrent checkouts. Push, tag or open a PR
only when asked.

- Commit your finished work yourself (D-48): the work the owner asked for is
  done and `pnpm check --quick` and the checks selected for the change pass. Then
  write the issue's result, which names the commit, or record evidence in
  the commit for work without an issue. Use small commits, one per outcome.
  Leave unfinished work in the tree and record it on the issue.
- Stage only your own files by name. Another session's finished work in the
  tree is committed separately, naming that session in the body; its
  unfinished work is left alone.
- A change that ends in one commit, or in a few that each leave `main` working,
  is committed on `main`. That is the normal case, also when other sessions
  work in the checkout.
- Work that would leave `main` half-built between commits gets a short-lived
  branch named after its issue, `gen-<number>-<short-name>` (Linear suggests
  one), in its own worktree. Other sessions stand on the shared checkout's
  branch, so the agent guard refuses to switch it. Merge back when the issue closes, then
  delete the branch and remove the worktree. Do not keep long-lived side
  branches.
- Commit your own changes, with an imperative subject of at most 72 characters
  prefixed `engine:`, `ui:`, `docs:` or `tooling:` (checks, runners and test
  repairs), and a body explaining why. Name the
  issue (`GEN-21`) in the body when the work is tracked.
- Uncommitted work is the only copy of itself. When a task pauses with changes
  in the tree, say so in an issue comment. A long pause with work
  that passes its checks may be committed as a checkpoint whose subject says
  it is unfinished.

## Related policies

[Testing](testing.md) owns check selection and evidence limits;
[UI parity](workflows/ui-parity.md) owns visual acceptance;
[the map](README.md) owns document locations;
[documentation maintenance](workflows/documentation.md) owns change closeout.
Read-only discussion, investigation and review do not automatically write memory.
