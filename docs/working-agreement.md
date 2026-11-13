# Working agreement

How agents work with the owner on Sphyrna. This applies in every harness and with every model. It is what keeps the experience the same whether the work happens in one conversation, in parallel sessions, or in a different tool.

## Language

- Code, identifiers, commit messages and everything under `docs/` are in English.
- Talk to the owner in the language they write in. Today that is Turkish.
- UI copy is English.

## Before acting

Decide what kind of request it is. That decides what you may change.

| Kind | Example | You may |
| --- | --- | --- |
| Discuss | "What should the next step be?" | Answer. Change nothing. |
| Investigate | "Why does X happen?", "Look at what is missing" | Read, trace and report with evidence. Propose a fix; apply it only when asked. |
| Change | "Add X", "Apply the proposals" | Change files within the request. Verify. Report. |
| Review | "Can you review this?" | Read and report findings. Change nothing. |

For a change that spans several components or is hard to reverse, first state the goal, the unknowns and what done means. Routine changes go straight ahead.

## Owner decisions and agent decisions

| The owner decides | The agent decides and states the assumption |
| --- | --- |
| Scope: what is built, cut or deferred (`roadmap.md`, inventory). | Internal structure, file names and module boundaries within the rules in `AGENTS.md`. |
| Product behavior that no spec covers and that is not obvious. | Wording and consistency fixes in docs that do not change meaning. |
| Anything that becomes an entry in `decisions.md`. | Test cases and fixtures that prove agreed behavior. |
| Visual choices the style guide does not settle (`STYLEGUIDE.md`, "When this guide is silent"). | The order of work inside an agreed step. |
| A new dependency with weight, cost or licensing impact. | Small, standard dev dependencies a step already implies. |

When a choice changes the outcome, the acceptance criteria or what you are allowed to do, ask instead of choosing.

## Presenting choices

- Give one recommendation and say why. Put it first.
- Compare options in a table when there are more than two dimensions.
- Keep facts, inferences and unknowns apart. Mark an inference as one.
- Ask one decision at a time, with what it changes. Do not ask what the repo or a sensible default can answer.
- When you review, split findings into owner decisions and mechanical fixes you can apply.

## Reporting

At the end of a task, say:

1. What changed and why, with links to files and lines.
2. Which checks ran and their results. If a check was skipped or failed, say so.
3. What is not verified.
4. What needs the owner's decision.

Then update your track in `status.md`.

## Verification

Follow `testing.md` (D-20). The owner prioritizes acceptance tests run against the actual application. Distinguish static quality checks, engine integration tests, fixture inspection and native app acceptance in reports. A scenario marked passed needs observed evidence; unavailable native automation is an explicit verification gap, never a silent browser/mock substitution. Add narrow code tests only when they protect a named risk or regression that stronger tests do not cover well.

## UI/UX alignment checkpoints

After batches of engine packages, the owner chooses when to run a UI/UX alignment
pass for the flows that already work. Do not infer that timing from package
completion. Align those flows to the approved designs without adding unsupported
capabilities. Functional acceptance does not establish design parity.

Record each pass in `design/ui-implementation-checkpoint.md`: the supported
screen/state, its design reference, implementation and verification status,
evidence, remaining gaps and owner visual review. Keep implemented, verified and
owner-reviewed distinct; fixture-only surfaces are not implemented app flows.

## Economy

The owner is careful with token use.

- Read only what the task needs; prefer a targeted search over reading whole files.
- Do not restate docs back to the owner. Link to them.
- Do not repeat a finding, question or offer the owner has already answered or passed over.

## One home per fact

Each kind of fact lives in exactly one doc. Other docs link to it instead of copying it.

| Fact | Home |
| --- | --- |
| What the product is, non-goals | `product.md` |
| A term | `glossary.md` |
| Why something constrains later work | `decisions.md` |
| Order of work, milestones | `roadmap.md` |
| What each track is doing now, handoffs | `status.md` |
| Engine shape, open engine questions | `architecture.md` |
| Exact behavior of a domain | `specs/<domain>.md` |
| Testing priorities, evidence and test execution policy | `testing.md` |
| Whether a T3 Code capability is kept | `reference/t3code-inventory.md` |
| Findings read from T3 Code or Orca | `reference/` |
| UI rules | `design/STYLEGUIDE.md` |
| Which Orca pattern carries a surface, owner answers on UI | `reference/orca-screens.md` |
| UI work agreed but not done | `design/ui-backlog.md` |
| App/design parity and evidence by working screen/state | `design/ui-implementation-checkpoint.md` |
| What each UI surface needs from the engine | `design/engine-needs.md` |

Do not leave durable knowledge in a conversation, a harness-specific note folder, a skill or a personal file. Another session, another harness or another model cannot see those.

## Parallel sessions

- Each session works in one track from `status.md` and changes only that track's paths.
- A shared doc listed in `status.md` is edited by one session at a time. Before editing one while another session is active, tell that session which files you are taking, and say when you are done.
- Never stash, reset or switch branches in a checkout another session uses.
- Once the repo has commits, a track that writes a lot of code works in its own branch or worktree.
- A vertical package may temporarily assign one implementation session the connected engine, shell and screen paths. Record that exception in `status.md` before dispatch; do not start competing writers on those paths. The coordination chat owns scope and review; the implementation chat delivers its package and reports back before taking another one.

## Git

- Commit only when the owner asks. Commit only files you changed.
- Message: an imperative summary of at most 72 characters, prefixed with the track (`engine:`, `ui:`, `docs:`), then a body that says why.
- Push, tag or open a pull request only when the owner asks.
