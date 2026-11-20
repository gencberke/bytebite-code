# Documentation map

Lookup index, not a startup reading list. [AGENTS](../AGENTS.md) routes each task;
[status](status.md) gives today's handoff. Read the relevant section of the owning
file, not every document in a category.

## One home per fact

| Need | Owner |
| --- | --- |
| Product scope, terms, delivery order | [Product](product.md), [glossary](glossary.md), [roadmap](roadmap.md), [capability inventory](reference/t3code-inventory.md) |
| Tasks, their state, blockers and owner decisions | Linear, under [tracking](workflows/tracking.md) |
| Where things stand and checkout constraints | [Status](status.md) |
| Journey definitions; evidence up to 2026-11-20 (closed, later evidence is in each issue's result) | [Journey record](journeys.md) |
| Old codes (A4, R5, U-17, PC-05…) | [Old identifier map](backlog.md#old-identifiers) |
| Agreed behavior / technical boundaries | Domain [specs](specs/README.md) / [architecture](architecture.md) |
| Open code structure changes | [Planned structure changes](architecture.md#planned-structure-changes), tracked under GEN-55 |
| How design, engine and the real app meet | [Separate tracks](workflows/journey.md#design-and-engine-on-separate-tracks) |
| Design principles, visual rules and engine requirements | [Style guide](design/STYLEGUIDE.md), [surfaces](design/surfaces.md), [Capy study](design/capy-appearance-study.md) for the frame, [engine needs](design/engine-needs.md) |
| Each surface's pinned design revision and acceptance state | [UI checkpoint](design/ui-implementation-checkpoint.md) |
| Work, handoffs and owner decisions | [Working agreement](working-agreement.md), task [workflows](workflows/README.md) |
| Check selection / execution details | [Testing policy](testing.md) / [native testing guide](testing-native.md) |
| Technical plan for substantial work | One [plan](plans/README.md) linked from its issue; no plan per chat or routine edit |
| Why a choice was made / previous observations | [Decisions](decisions.md) / [archive](archive/README.md) |
| Findings from other projects | [References](reference/README.md) |

Specs/design define intended behavior; code shows implementation; observations
apply to their recorded build. Later accepted decisions supersede earlier ones;
review suggestions do not. Update the owning fact when it changes. Preserve
history and residual work through [documentation maintenance](workflows/documentation.md).

## Development commands

Run from the repository root. Test selection and commands live in testing.

| Command | Use |
| --- | --- |
| `pnpm install` | Install pinned workspace dependencies. |
| `pnpm check` | Run every static, app, engine and native check and report each result; see [testing](testing.md#command-routes). Opens test windows. |
| `pnpm check --quick` | The same without the native app run: no windows, a few minutes, safe beside other work. Not a full pass. |
| `pnpm dev:mock` | Legacy isolated mock reference at `/mock.html`; frozen product simulation, no provider or real store. |
| `pnpm test:engine --suite <target> [--test <name>]` | Run one staged engine suite/test; unknown or ambiguous selections fail. |
| `pnpm check:rust-boundaries` | Reject forbidden Rust normal/build dependency paths. |
| `pnpm test:tooling` | Check boundary and engine-selector behavior. |
| `pnpm test:app` | Check controller, history and source ordering and reset behavior on the real source. |
| `pnpm test:app:mock-world` | Legacy mock-world app tests, reported apart from real-app evidence (D-56). |
| `pnpm --dir apps/desktop test` | Run the rendered-component tests (`apps/desktop/tests/*.test.tsx`). |
| `pnpm test:native --mock` | Replay retained legacy mock cases in isolated native WebKit; not a new-feature delivery gate. |
| `pnpm dev` | Build the runtime launcher and run the ordinary native app (`tauri dev`); providers are detected at runtime. |
| `pnpm --dir apps/desktop fixtures` | Open the design fixture gallery. |
| `pnpm check:ui` | Reject class names that break the mechanical rules of the [style guide](design/STYLEGUIDE.md#verifying-ui-work). |
| `node scripts/ui-capture.mjs --out <folder>` | Needs a desktop Vite server already running at `--origin` (default `http://127.0.0.1:5179`, which no package script serves): start `pnpm --dir apps/desktop exec vite --host 127.0.0.1 --port 5179 --strictPort`, or point `--origin` at another running server. Capture every fixture state and mock stage, light and dark, for before/after pictures of a UI change; `--palettes neutral,warm,cool` adds the color themes. |
| `pnpm --dir apps/desktop cosmos` | Open opt-in interactive component previews; see [UI tooling](workflows/ui-tooling.md). |
| `pnpm --dir apps/desktop check:cosmos` | Typecheck previews and run selected SDK pattern checks. |
| `pnpm --dir apps/desktop test:ui-patterns` | Run the selected UI SDK pattern checks. |
| `pnpm contracts` / `pnpm contracts:check` | Generate Rust-derived UI types / reject stale output. |

Project settings for agents: `.claude/settings.json` (Claude Code) and
`.codex/config.toml` with `.codex/hooks.json` (Codex) pre-approve the Linear
tools and register the tracking reminder; see [tracking](workflows/tracking.md#access).
Harness adapters such as the [Claude design-review agent](../.claude/agents/design-reviewer.md)
point to shared workflows. Obsidian contains optional personal thoughts/links;
no shared technical rule or acceptance state belongs only there or in a private chat.
