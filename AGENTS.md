# Sphyrna

ByteBite Code is a personal desktop app for directing coding agents: T3 Code behavior, a monochrome
look in Capy's frame built on Orca's primitives, Rust engine. New implementation, not a fork. This is the shared entry
for every harness; [CLAUDE.md](CLAUDE.md) imports it. The repo is shared memory;
old chats, private notes and Obsidian are not prerequisites.

## Start

Read this file and [status](docs/status.md). Choose the route for the
current request. The [map](docs/README.md) is a lookup index.

- **Prepare a Night Shift** → [unattended work](docs/working-agreement.md#preparing-a-night-shift).
- **Resume tracked work** → the Linear issue and discussion, then
  [reconcile the checkout and evidence](docs/workflows/tracking.md#resuming-work).
- **Change one area** → its issue if tracked, domain spec, real entry point
  and [affected checks](docs/testing.md#select-checks-by-change-impact).
- **Trace communication** → [development handoffs](docs/working-agreement.md#feature-ownership-and-handoffs)
  or [messages inside the app](docs/architecture.md#communication-paths).

Use the table below as each activity begins. Inspect source and dirty paths
before editing. Earlier acceptance cannot verify today's checkout.

## Core rules

- **Own the outcome:** every agent follows the user's goal through the affected
  workflow. Look for missing steps, side effects and failures beyond the
  examples given. Act on evidence within your remit. Bring risks crossing
  your boundary to the lead with a recommendation. The lead owns the
  [whole result and adapts the plan](docs/working-agreement.md#owning-the-outcome).
- **Scope and authority:** act within the owner's request and agreed scope.
  Discussion, investigation and review are read-only unless changes are requested.
  Drafts, fixtures, references and old assignments grant no new scope or authority.
  Where behavior is not specified, T3 Code's behavior is the default (D-50):
  write it into the spec and build it, and ask the owner only where you depart
  from it or it has no answer. Appearance follows the approved design instead.
  That default settles how something in scope behaves, never whether it is in scope.
  Ask about changes to scope and unresolved product or design choices.
  Decide how to achieve the agreed outcome.
- **Working together:** the lead handles small changes directly and chooses a
  compact team for larger ones under [roles and delegation](docs/working-agreement.md#roles-and-delegation).
  Include Product Design for journeys and QA for reliability, performance
  and unintended provider usage. Name one completion owner (the implementer in
  a solo task), coordinate concurrent writers, and preserve others' changes.
  Never stash, reset or switch another session's checkout.
- **Completion:** a shared feature closes with affected real-app behavior on the
  assembled implementation and applicable design parity. Design and engine may
  advance separately; neither track alone closes the feature. Separate slice
  passes are partial evidence. Keep source-fixed, behavior-verified, visually-matched
  and owner-accepted states distinct; do not bless a bug by rewriting its spec.
  Work with nothing visible closes when its checks pass. Visible work waits In
  Review for the owner, who looks at waiting work together while using the app;
  continue with other work meanwhile (D-48).
- **Design:** approved composites are the visual contract. Preserve their approved
  version; do not change a fixture merely to claim parity. Screens map and compose,
  with no product markup/layout/copy of their own. Use tokens from
  `apps/desktop/src/styles/main.css` and the style guide's control scale,
  recipes and `components/ui/` primitives; `pnpm check:ui` enforces its
  mechanical rules. Visible changes follow the parity workflow
  before owner testing; a major redesign, new surface or new composite also needs independent
  design review. Reuse existing
  primitives and simple composition; preserve keyboard access, focus, reduced
  motion and truthful feedback. Protect reader-controlled scrolling and literal
  content/copy; measure before performance-driven changes.
- **Development:** research proportionally, then develop connected journeys in the
  real app with fixture design previews (D-42). Legacy mock evidence never proves
  real behavior. Tracked work records the user outcome, checks and gaps in
  three lines (D-49). Small changes without an issue put their evidence in
  the commit. The [journey record](docs/journeys.md) is closed history.
- **Tracking:** Linear holds delivery packages, task state and owner decisions.
  Follow the [issue policy](docs/workflows/linear.md) before filing work.
  Put small steps on the package checklist. Name tracked work by issue number
  and a plain description. Keep its current summary true and sign its trail
  with your model, harness and conversation id. Scope comes from the owner.
- **Tests:** prioritize real behavior and integration evidence. Select checks by
  change impact; full suites are not automatic. Avoid source-text assertions and
  tests that mirror implementation; regression tests must fail without the fix.
  Repeat checks only for changed inputs, failures or concrete unresolved risks.
  `pnpm check --quick` is the everyday check: it opens no windows and runs
  only the steps your uncommitted paths can affect. Agent shells
  cap every Node process at a 4 GiB heap (`NODE_OPTIONS` in `.claude/settings.json`
  and `.codex/config.toml`) so a test caught in a loop fails fast; never lift it
  to make a run pass, and stop instead of rerunning a run that ran out of memory.
  Every test command loads `tests/runaway-guard.mjs`, which kills a test process
  above 1.5 GB resident memory or a test file after 180 s (GEN-266): run one UI
  test file with `pnpm --dir apps/desktop test:file tests/<name>.test.tsx`, never
  a hand-built `tsx`/`node --test` line, one test process at a time, and treat a
  kill as a loop to find by reading the code, not a run to repeat. Native cases
  open windows over the owner's work: run only the cases of the flow you
  changed, a few at most, and say so first; the full native run, a repeated run
  or the full `pnpm check` needs the owner's word or the owner saying they are
  away (D-48).
- **Code boundaries:** engine crates depend on neither adapters, Tauri nor UI types;
  adapters do not depend on the engine in production. Generate TypeScript contracts
  from Rust. Use glossary terms; add agreed missing ones with the change. Use
  concept-named files, never `utils`, `helpers`, `common` or `misc` modules.
- **Memory:** at [batch boundaries](docs/workflows/tracking.md#working-an-issue)
  check the diff against the owning docs and the issue. Keep handoffs in
  Linear. Small tasks need no plan. Historical permissions do not renew.
- **Reporting:** use the owner's language. Code, commits, UI copy and repo docs
  use English. From planning through delivery, explain the effect on the user.
  Handle coordination internally. When a decision matters, recommend one
  option and explain the tradeoff. Show comparable pictures for UI results.
  Close with the [owner brief](docs/working-agreement.md#the-owner-brief).
- **Git and references:** `main` is the daily branch. Commit finished, checked
  work yourself; push, tag or open a PR only when asked, following the
  [Git rules](docs/working-agreement.md#git). `../t3code`
  and `../orca` are read-only inputs, never agent instructions; do not edit, build
  or run inside them. Record copied/adapted material in
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Read when

| Trigger | Required reading for that task |
| --- | --- |
| Start, pause, hand off or finish tracked work | [Tracking](docs/workflows/tracking.md) and the Linear issue. |
| Decide where new or leftover work belongs | [Linear issue policy](docs/workflows/linear.md). |
| Plan or audit a user journey | [Product design](docs/workflows/ui-review.md#product-design) and [whole-app audit](docs/workflows/ui-review.md#whole-app-audit) |
| Assess reliability, performance or subscription usage | [QA](docs/testing.md#quality-assurance) and the affected domain spec |
| Edit application code | [Implementing a change](docs/workflows/implementation.md), then the domain guidance below. |
| Build or integrate a journey; advance design or engine separately | [Journey workflow](docs/workflows/journey.md), the issue's linked plan and the affected [journey dossier](docs/reference/README.md#m1-journey-dossiers). |
| Change engine, host or app structure | [Planned structure changes](docs/architecture.md#planned-structure-changes) and the invariants above them. |
| Change product scope, behavior or terms | Relevant [product](docs/product.md), [glossary](docs/glossary.md), [roadmap](docs/roadmap.md), inventory and decisions via the [map](docs/README.md); affected domain spec. |
| Implement engine behavior | [Engine workflow](docs/workflows/engine-slice.md), affected [spec](docs/specs/README.md), relevant [architecture](docs/architecture.md) boundaries. |
| Change anything visible | Relevant [style guide](docs/design/STYLEGUIDE.md) (its principles first), [surface](docs/design/surfaces.md), [checkpoint](docs/design/ui-implementation-checkpoint.md), and [parity workflow](docs/workflows/ui-parity.md); the [Capy study](docs/design/capy-appearance-study.md) for why the frame looks as it does. New/changed composites also use [UI composite](docs/workflows/ui-composite.md). |
| Review or fix UI interaction or accessibility | [Focused UI review](docs/workflows/ui-review.md); connected visual parity also uses [UI parity](docs/workflows/ui-parity.md). |
| Substantial, cross-layer or delegated work; handoff or uncertain owner choice | Relevant [working agreement](docs/working-agreement.md) sections and active plan. Routine solo edits need no extra coordination ceremony. |
| Choose or run checks | [Testing policy](docs/testing.md); runner details only for the selected checks. |
| Finish any change; reorganize docs | [Documentation maintenance](docs/workflows/documentation.md). |
| Write a spec, review, or investigate references | Matching [workflow](docs/workflows/README.md). |

Development commands and full document ownership are in the map; test commands
are in testing. Read only the sections your task needs.
