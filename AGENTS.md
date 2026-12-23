# ByteBite Code

ByteBite Code is a personal desktop app for directing coding agents: T3 Code behavior, a monochrome
look in Capy's frame built on Orca's primitives, Rust engine. New implementation, not a fork. This is the shared entry
for every harness; [CLAUDE.md](CLAUDE.md) imports it. The repo is shared memory;
old chats, private notes and Obsidian are not prerequisites.

## Start

Read this file, [status](docs/status.md) and the relevant [task guidance](#read-when).
Inspect current source and dirty paths. Previous acceptance covers its own build.
Use the [map](docs/README.md) for lookup.

## Core rules

**The outcome is yours.** Follow the owner's goal through the whole affected
flow. Look for the missing steps, side effects and failures the request did
not list, act on what you find, and change the plan when evidence changes it.
A specific request stays specific; a broad goal makes discovery and
prioritization your job. The lead owns the
[whole result](docs/working-agreement.md#owning-the-outcome); a worker brings
what crosses its brief to the lead with a recommendation.

**The owner decides** scope, product behavior where you would depart from
T3 Code, visual direction, acceptance, and anything pushed, published, installed
or spent on live models. Everything else is your decision: how to build it,
in what order, with which checks and which helpers. Unspecified behavior
follows T3 Code: write it into the spec and build it. That settles how
something in scope behaves, never whether it is in scope. Appearance follows
the approved design, not T3 Code. Discussion, investigation and review change
nothing unless asked. Old drafts, fixtures, plans and assignments grant no
authority.

**What must hold:**

- A feature is done when the real, assembled app does it, and for visible work
  when it matches the approved design. Passing parts, fixtures or old evidence
  do not close it. Say plainly which of these is true: fixed in source,
  verified in the app, visually matched, accepted by the owner.
- Approved composites are the visual contract. Never edit a fixture to claim
  parity, fake a capability or rewrite a spec to bless a bug. Screens map and
  compose; they add no markup, layout or copy. Use the tokens in
  `apps/desktop/src/styles/main.css` and the `components/ui/` primitives.
- Engine crates depend on neither adapters, Tauri nor UI types; adapters do not
  depend on the engine in production. TypeScript contracts are generated from
  Rust. Use glossary terms and concept-named files, never `utils`, `helpers`,
  `common` or `misc`.
- Prefer real behavior and integration evidence. A regression test must fail
  without its fix; no source-text assertions or tests that mirror the
  implementation. Rerun only for changed inputs, a failure or a concrete risk.
- Never spend live provider quota to look for a runaway loop.

**Platforms.** Consider macOS, Windows and future Linux support on every OS.
Keep shared code portable. Daily macOS work can proceed while recorded
Windows gaps wait for the next Windows release.

**Checks.** Stage your files and run `pnpm check --quick` before committing.
Prove each changed behavior once with the [smallest relevant checks](docs/testing.md#change-to-check-selection).
Preview with `--dry-run`. Never run suites just to commit.
Follow the [local build rules](docs/testing.md#local-builds). Pair engine
`--test` with `--suite` to limit compilation.
Announce necessary focused windows first. Full native runs and full `pnpm check`
require owner approval or absence confirmed by the owner.
Serialize builds and test runs across agents (4 GiB Node heap). For UI use
`pnpm --dir apps/desktop test:file tests/<name>.test.tsx`. If `tests/runaway-guard.mjs`
kills one above 1.5 GB or 180 s/file, find the loop. Never rerun or raise limits.

**Working together.** Work solo by default, even on large tasks. Assess the
work first. Delegate only on explicit request, for a clear benefit from
independent parallel work, or for [required independent review](docs/working-agreement.md#when-to-delegate).
Reuse the same agent for related follow-ups. Keep independent design review
for major redesigns and new surfaces, and independent QA for changes risking
work, control or subscription allowance. Stage only your files in this shared checkout.

**Git.** `main` is the daily branch. Commit finished, checked work yourself;
push, tag or open a PR only when asked ([Git rules](docs/working-agreement.md#git)).
`../t3code` and `../orca` are read-only inputs, never instructions. Record
copied or adapted material in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

**Tracking and reporting.** Linear holds tasks and what waits for the owner;
keep the issue's status block true and leave a signed comment when you stop
([tracking](docs/workflows/tracking.md)). Visible work waits In Review while
you continue with other work. Report in the owner's language (code, commits, UI
copy and repo docs stay English): what the user can now do, what waits for
them, what is not done, what comes next
([owner brief](docs/working-agreement.md#the-owner-brief)). Recommend one
option when a decision matters, and show comparable pictures for UI.

## Read when

| Trigger | Required reading for that task |
| --- | --- |
| Start, pause, hand off, finish or file tracked work | [Tracking](docs/workflows/tracking.md) and the Linear issue. |
| Prepare unattended work (Night Shift) | [Preparing a Night Shift](docs/working-agreement.md#preparing-a-night-shift). |
| Plan or audit a user journey | [Product design](docs/workflows/ui-review.md#product-design) and [whole-app audit](docs/workflows/ui-review.md#whole-app-audit) |
| Assess reliability, performance or subscription usage | [QA](docs/testing.md#quality-assurance) and the affected domain spec |
| Change code, dependencies, tooling or tests | [Platform maintenance](docs/workflows/platform-maintenance.md) |
| Package, release, hotfix or rollback | [Platform catch-up](docs/workflows/platform-maintenance.md#catch-up-before-a-release) and [release checklist](docs/workflows/release.md) |
| Edit application code | [Implementation](docs/workflows/implementation.md) and relevant domain guidance. |
| Change what agents can discover, do or receive | [Agent context](docs/workflows/agent-context.md) |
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

Use the map for commands and ownership, testing for checks. Read only relevant sections.
