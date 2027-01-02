# ByteBite Code

ByteBite Code is a desktop workspace for directing coding agents across
harnesses and models. Users follow durable Sessions, run parallel work and
review the result in one place. Keep it responsive, predictable and economical
with local resources and model allowance. Preserve work and user control.

## Start

[CLAUDE.md](CLAUDE.md) imports this shared entry. Read the request, inspect
the relevant source and dirty paths, then use [only the route you need](#read-when).
Use the [map](docs/README.md) for lookup and [status](docs/status.md) for
project catch-up. Earlier chats, private notes and sibling repos are optional.

- **Contributing from a fork or clone?** Follow [Contributing](CONTRIBUTING.md).
  Start a topic branch from the original repo’s latest `main`, or `rust`
  for a public issue or PR targeting the GPUI desktop. Skip private tracking,
  maintainer Git rules, publishing and personal agent settings. Use this
  route if maintainer access or assignment is unclear.
- **Maintaining the owner's checkout?** Follow the maintainer rules below.
  A task, plan, old approval or available tool grants no extra authority.

For the **Rust desktop** on branch `rust`, start with the
[shared source and handoff](docs/plans/native-rust-desktop.md#switching-development-machines)
and [build and test routes](docs/platforms.md#rust-desktop-candidate).
Edit the GPUI window in `apps/native`. The React components, CSS tokens,
fixtures and Tauri commands below apply to `apps/desktop`, which remains a
comparison reference. Check visible changes in the actual target window.

## Core rules

**The outcome is yours.** Follow the owner's goal through the whole affected
flow. Look for the missing steps, side effects and failures the request did
not list, act on what you find, and change the plan when evidence changes it.
A specific request stays specific; a broad goal makes discovery and
prioritization your job. The main agent owns the
[whole result](docs/working-agreement.md#owning-the-outcome); a worker brings
what crosses its brief to the main agent with a recommendation.

**Decide at the right level.** Solve small in-scope product and technical
details. Explain meaningful UX improvements and proceed. Ask before expanding
scope, setting a new visual direction, risking user data or spending beyond
authorization. Follow [decision boundaries](docs/working-agreement.md#owner-decisions-and-agent-decisions)
when uncertain. Discussion, investigation and review are read-only unless
asked otherwise. For unresolved feature choices, [research](docs/workflows/journey.md#research-protocol)
before recommending a solution.

**What must hold:**

- A feature is done when the real, assembled app does it, and for visible work
  when it matches the approved design. Passing parts, fixtures or old evidence
  do not close it. Say plainly which of these is true: fixed in source,
  verified in the app, visually matched, accepted by the owner.
- Use the [right reference](docs/workflows/ui-parity.md#choose-the-reference) for each state. Never edit a fixture to claim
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

**Platforms.** Maintain macOS, Windows and Linux together. Trace shared
changes across all three. Verify locally and record target-specific gaps
for the next [platform check](docs/workflows/platform-maintenance.md).
Daily work can proceed while checks on other systems are pending.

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
for major redesigns, new surfaces and new composites, and independent QA for changes risking
work, control or subscription allowance. Stage only your files in this shared checkout.

**Maintainers.** Commit finished work under the [Git rules](docs/working-agreement.md#git).
Only push, tag, publish, install, open PRs or spend live quota with authority
for that action. For [tracked work](docs/workflows/tracking.md), keep Linear
current and leave a signed handoff or result. Report the outcome, evidence,
gaps and decisions in the owner's language. Write code, commits, UI copy
and repo docs in English.

## Read when

Start with the affected section. Follow a second link only to resolve a
specific question. Keep acceptance tied to the tested revision.

| Task | Entry point |
| --- | --- |
| Small UI correction | [Style principles](docs/design/STYLEGUIDE.md#principles) and [visual comparison](docs/workflows/ui-parity.md). Find the affected component and state. For a list of affected previews use `pnpm fixtures:affected`. |
| Design a feature or change an interaction | [Product design](docs/workflows/ui-review.md#product-design) and the [journey](docs/workflows/journey.md). Use the affected [spec](docs/specs/README.md) and [surface](docs/design/surfaces.md). |
| Change application code or an agent's tools | [Implementation](docs/workflows/implementation.md) or [agent context](docs/workflows/agent-context.md) |
| Change structure, dependencies, tooling or platform behavior | [Architecture](docs/architecture.md#invariants-to-preserve) and relevant [platform guidance](docs/workflows/platform-maintenance.md) |
| Check reliability, resource use or model activity | [QA](docs/testing.md#quality-assurance) and the affected contract |
| Coordinate work, delegate or prepare a Night Shift | [Working agreement](docs/working-agreement.md) and the assigned plan if any |
| Prepare, publish or recover a release | [Release checklist](docs/workflows/release.md) |
| Review, write a spec or investigate references | [Workflow index](docs/workflows/README.md) |
| Finish a change | Update the owning fact if it changed. Use [maintenance](docs/workflows/documentation.md) for moves or planned work. |
