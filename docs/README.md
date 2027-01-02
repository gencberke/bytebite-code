# ByteBite Code documentation

New here? [Install the app and try a session](../README.md#install-bytebite-code),
[report a problem or contribute](../CONTRIBUTING.md), or follow a message
through the [application layers](architecture.md#communication-paths).
The links below include maintainer notes and private Linear records.
You can run the app and contribute without a Linear account.

## Documentation map

Lookup index, not a startup reading list. [AGENTS](../AGENTS.md) routes each task;
[status](status.md) gives today's handoff. Read the relevant section of the owning
file, not every document in a category.

## Returning to the project

| Question | Start here |
| --- | --- |
| How do I continue Rust desktop work on another machine? | [Shared branch](plans/native-rust-desktop.md#switching-development-machines) → [GPUI ownership](reference/native-rust-ownership.md) → [build and test](platforms.md#rust-desktop-candidate) |
| What needs attention today? | [Reading the board](workflows/tracking.md#reading-the-board) |
| Who evaluates the complete experience? | [Roles](working-agreement.md#roles-and-delegation) → [whole-app audit](workflows/ui-review.md#whole-app-audit) → [subscription usage](testing.md#subscription-usage) |
| What shipped and what is in scope now? | [Published builds](https://github.com/gencberke/bytebite-code/releases) → [current capabilities](status.md) → [scope](roadmap.md#later-milestone-work-in-linear) |
| Which development session owns a change? | [Main agent and workers](working-agreement.md#the-main-agent) → [handoff](working-agreement.md#feature-ownership-and-handoffs) → [current issue](workflows/tracking.md#resuming-work) |
| How does a message reach a provider or another Session? | [Communication paths](architecture.md#communication-paths) → [Session tools and delivery](specs/session-delegation.md) |
| Where do I discuss an existing design or verify a fix? | [Design checkpoint](design/ui-implementation-checkpoint.md) → [comparison](workflows/ui-parity.md) → [owner acceptance](workflows/tracking.md#issues-with-visible-ui) |
| Is an old plan still actionable? | [Plan lifecycle](plans/README.md), [issue policy](workflows/tracking.md#where-work-belongs) and the current request |

## One home per fact

| Need | Owner |
| --- | --- |
| Product scope, terms, delivery order | [Product](product.md), [glossary](glossary.md), [roadmap](roadmap.md), [capability inventory](reference/t3code-inventory.md) |
| Packages, their state, blockers and owner decisions | Linear, under [tracking](workflows/tracking.md) |
| Where things stand and checkout constraints | [Status](status.md) |
| Journey research and historical delivery evidence | [Journey dossiers](reference/README.md#m1-journey-dossiers), [closed journey record](journeys.md). Later evidence is in each issue's result. |
| Old codes (A4, R5, U-17, PC-05…) | [Old identifier map](backlog.md#old-identifiers) |
| Agreed behavior / technical boundaries | Domain [specs](specs/README.md) / [architecture](architecture.md) |
| How an agent makes an application code change | [Implementing a change](workflows/implementation.md) |
| Keeping model instructions and tools current | [Agent context](workflows/agent-context.md) |
| Maintaining macOS, Windows and Linux and tracking deferred checks | [Platform maintenance](workflows/platform-maintenance.md) |
| Prepare Beta or Stable from macOS or Windows with `pnpm release:prepare`, verify downloads and recover | [Release checklist](workflows/release.md#manual-release-checklist) |
| Open code structure changes | [Planned structure changes](architecture.md#planned-structure-changes), tracked under GEN-55 |
| How design, engine and the real app meet | [Separate tracks](workflows/journey.md#design-and-engine-on-separate-tracks) |
| Design principles, visual rules and engine requirements | [Style guide](design/STYLEGUIDE.md), [surfaces](design/surfaces.md), [engine needs](design/engine-needs.md) |
| Each surface's pinned design revision and acceptance state | [UI checkpoint](design/ui-implementation-checkpoint.md) |
| Work, handoffs and owner decisions | [Working agreement](working-agreement.md), task [workflows](workflows/README.md) |
| Check selection / execution details | [Testing policy](testing.md) / [Tauri](testing-native.md) / [GPUI](../tests/native-rust/README.md#check-a-local-workflow) |
| What works on each desktop OS and how to build it | [Platforms](platforms.md) · [Windows](platforms.md#building-on-windows) · [Linux](platforms.md#building-on-linux) |
| Pair a computer, run a private gateway or diagnose a disconnect | [Remote access](remote-access.md) |
| Technical plan for dependencies, risk or handoffs | One [plan](plans/README.md) linked from its issue; no plan per chat or routine edit |
| Why a choice was made / previous observations | [Decisions](decisions.md) / [archive](archive/README.md) |
| Findings from other projects | [References](reference/README.md) |

Specs/design define intended behavior; code shows implementation; observations
apply to their recorded build. Later accepted decisions supersede earlier ones;
review suggestions do not. Update the owning fact when it changes. Preserve
history and residual work through [documentation maintenance](workflows/documentation.md).

## Development commands

Run from the repository root. For the GPUI desktop see the
[Rust candidate](platforms.md#rust-desktop-candidate).
The desktop commands `pnpm dev`, `pnpm native:build`, `pnpm test:native`
and `pnpm package` target Tauri. See [testing](testing.md) for check selection.

| Command | Use |
| --- | --- |
| `pnpm install` | Install pinned workspace dependencies. |
| `pnpm docs:check` | Validate local links in the README and contribution guide, documentation navigation, anchors, plan lifecycle, spec structure and core-doc word budgets. Pair with a whitespace check for docs-only changes. |
| `pnpm check` | Run the aggregate quality, app and engine checks plus the default deterministic native run. Opens test windows and needs the owner's word. See [testing](testing.md#command-routes) for coverage and results. |
| `pnpm check --quick` | Check staged paths, or working tree changes if nothing is staged. Preview with `--dry-run`. Run [affected behavior checks](testing.md#change-to-check-selection) once. Only `pnpm check --quick --all` runs all 15 non-window steps. |
| `pnpm test:engine --suite <target> [--test <name>]` | Run one staged engine suite/test; unknown or ambiguous selections fail. |
| `pnpm check:rust-boundaries` | Reject forbidden Rust normal/build dependency paths. |
| `pnpm check:platform-seams` | Reject Rust code that names an operating system outside the listed [platform seams](workflows/platform-maintenance.md#platform-seams); `node scripts/platform-seams.mjs --list` prints every file that names one. Not part of `pnpm check` until the owner accepts the seam rule. |
| `pnpm test:tooling` | Test spec structure, Rust boundary checks, engine test selection, aggregate outcomes, and native runner argument, fixture-pair and measurement tooling. |
| `pnpm test:app` | Check controller, history and source ordering and reset behavior on the real source. |
| `pnpm --dir apps/desktop test` | Run the rendered-component tests, including the selected UI SDK pattern checks (`apps/desktop/tests/*.test.tsx`). |
| `pnpm remote:build` | Build the locked browser transport, web client and Linux gateway. See the [gateway runbook](../packaging/remote/README.md) for prerequisites. |
| `CHROME_BIN=/absolute/path/to/chromium pnpm test:connected:linux` (also [macOS](../packaging/remote/README.md#verify-the-integrated-application) and Windows) | Check pairing, a shared Session, transfer, terminal and revocation with two acceptance desktops, a temporary gateway and isolated browsers. |
| `pnpm dev` | Build the runtime launcher and run the Tauri app (`tauri dev`); providers are detected at runtime. It uses the development identifier `dev.bytebite.code.dev`, so it never shares the installed app's store. On Windows see [platforms](platforms.md#building-on-windows) for the prerequisites and what the app cannot do yet. |
| `pnpm package` | Build the signed `ByteBite Code.app` (identifier `dev.bytebite.code`) with its launcher, MIT license and third-party notices, and check it against the [original package contract](archive/release-0.1.0.md#what-the-package-contains): file allowlist, no fixtures or test hooks in the page, no acceptance code in the executable, identity, version and signature. `--identity` names the signing identity when the keychain holds more than one. The record lands in `artifacts/package/`. |
| `pnpm release <beta\|stable>` | Prepare the next Beta (`X.Y.Z-beta.N`) or Stable (`X.Y.Z`) version across `Cargo.toml`, `apps/desktop/package.json`, `tauri.conf.json` and `Cargo.lock` without committing or pushing. Accepts optional `patch`, `minor`, `major` or an explicit version, plus `--dry-run`. |
| `pnpm fixtures:affected` | List affected gallery previews without a browser. Add `--base <commit>` for a branch or release comparison. See [preview selection](workflows/ui-tooling.md#affected-previews). |
| `pnpm --dir apps/desktop fixtures` | Open the design fixture gallery. |
| `pnpm check:ui` | Reject class names that break the mechanical rules of the [style guide](design/STYLEGUIDE.md#verifying-ui-work). |
| `node scripts/ui-capture.mjs --out <folder>` | Needs a desktop Vite server already running at `--origin` (default `http://127.0.0.1:5179`, which no package script serves): start `pnpm --dir apps/desktop exec vite --host 127.0.0.1 --port 5179 --strictPort`, or point `--origin` at another running server. Capture every fixture state, light and dark, for before/after pictures of a UI change; `--palettes neutral,warm,cool` adds the color themes. |
| `pnpm --dir apps/desktop cosmos` | Open opt-in interactive component previews; see [UI tooling](workflows/ui-tooling.md). |
| `pnpm --dir apps/desktop check:cosmos` | Focus on Cosmos types and selected SDK pattern checks. Both are included in aggregate checks. |
| `pnpm --dir apps/desktop test:ui-patterns` | Run only the selected UI SDK pattern checks, also covered by the rendered-component suite. |
| `pnpm contracts` / `pnpm contracts:check` | Generate Rust-derived UI types / reject stale output. |

Project settings for agents: `.claude/settings.json` (Claude Code) and
`.codex/config.toml` (Codex) pre-approve the Linear tools. See
[tracking](workflows/tracking.md#access). Both project configs also print
one brief reminder to the agent after context compaction (`SessionStart`,
`compact`) and run `scripts/agent-guard.mjs` before shell commands and edits:
it checks literal Git commands in the shared checkout, direct edits and
common shell writes to `../t3code` and `../orca`. It follows literal `cd` and
`git -C` paths. Dynamic shell expressions, scripts and aliases can escape
detection. Install dependencies first and review the project hooks in Codex via
`/hooks` before first use.
Harness adapters such as the [Claude design-review agent](../.claude/agents/design-reviewer.md)
point to shared workflows. Obsidian contains optional personal thoughts/links;
no shared technical rule or acceptance state belongs only there or in a private chat.
