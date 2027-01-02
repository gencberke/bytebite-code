# Historical records

Assignments, milestone specifications, delivery evidence and review snapshots.
They preserve what was asked or observed at that time. They are not current
instructions, permissions, product specs or a second live backlog. Start at
[status](../status.md) and the [documentation map](../README.md).

Bodies retain original source/artifact paths and statuses; read their historical
notice. Raw evidence under `artifacts/` is local and ignored by Git, so another
checkout may need a transfer or rerun. The recorded result and build identity
remain useful provenance; absence is never a fresh pass. A later correction is
a dated annotation or successor link, not silent rewriting of an observation.

[Session delegation build notes](delegation-build-notes.md) preserve the source pins and delivery sequence.

[Earlier visual references](design-pins-2026-12-13.md) preserve the original design revisions and comparisons.

## Plans retired on 2027-01-02

[Native redraw boundaries and recovery](native-rust-view-boundaries.md)
records the step 5 trial. The [desktop plan](../plans/native-rust-desktop.md#start-or-resume)
owns the remaining cross-platform checks and replacement decision.

## Plans retired on 2026-12-31

| Delivery record | Current contract | Related work |
| --- | --- | --- |
| [Native structure phase](native-rust-structure.md) | [package ownership](../reference/native-rust-ownership.md), [architecture](../architecture.md) | [GEN-410](https://linear.app/gencberke/issue/GEN-410) stays open for steps 6 and 7 |

## Plans retired on 2026-12-27

Earlier links to `docs/plans/<name>.md` resolve here by the same filename and
heading. Surviving limits remain in the linked specs and each archived notice.

| Delivery record | Current contract | Closed issues |
| --- | --- | --- |
| [Documentation and project workflows](documentation.md) | [documentation maintenance](../workflows/documentation.md), [documentation map](../README.md) | [GEN-379](https://linear.app/gencberke/issue/GEN-379) |
| [Multi-Session workspace](multi-session.md) | [Projects and Sessions](../specs/projects-and-sessions.md#multi-session-navigation) | [GEN-329](https://linear.app/gencberke/issue/GEN-329), [GEN-366](https://linear.app/gencberke/issue/GEN-366), [GEN-367](https://linear.app/gencberke/issue/GEN-367) |
| [OpenCode provider adapter](opencode-adapter.md) | [OpenCode](../specs/opencode.md) | [GEN-302](https://linear.app/gencberke/issue/GEN-302) |
| [Provider activity](provider-activity.md) | [provider diagnostics](../specs/provider-diagnostics.md), [usage limits](../specs/usage-limits.md), [usage history](../specs/usage-history.md) | [GEN-369](https://linear.app/gencberke/issue/GEN-369) |

## Plans retired on 2026-12-25

Earlier issue links to `docs/plans/<name>.md` resolve here by the same
filename and heading. Recover originals with `git show 96c4f0cc:docs/plans/<name>.md`.
The linked issues retain separate decisions, measurement and platform work.

| Delivery record | Current contract | Related work |
| --- | --- | --- |
| [The agent endpoint](agent-endpoint.md) | [session-delegation](../specs/session-delegation.md) | [GEN-302](https://linear.app/gencberke/issue/GEN-302) |
| [Delivery recovery](delivery-recovery.md) | [session-delegation](../specs/session-delegation.md) | — |
| [Diff line comments](diff-comments.md) | [workspace-changes](../specs/workspace-changes.md) | — |
| [External Sessions](external-sessions.md) | [external-sessions](../specs/external-sessions.md) | [GEN-345](https://linear.app/gencberke/issue/GEN-345) |
| [Live conversation](live-conversation.md) | [session-lifecycle](../specs/session-lifecycle.md) | [GEN-220](https://linear.app/gencberke/issue/GEN-220), [GEN-225](https://linear.app/gencberke/issue/GEN-225), [GEN-35](https://linear.app/gencberke/issue/GEN-35) |
| [M2 stabilization](m2-stabilization.md) | [session-delegation](../specs/session-delegation.md) | [GEN-70](https://linear.app/gencberke/issue/GEN-70), [GEN-335](https://linear.app/gencberke/issue/GEN-335), [GEN-225](https://linear.app/gencberke/issue/GEN-225), [GEN-35](https://linear.app/gencberke/issue/GEN-35) |
| [M3 reliability review](m3-review.md) | [session-search](../specs/session-search.md) | [GEN-345](https://linear.app/gencberke/issue/GEN-345) |
| [Provider communication diagnostics](provider-diagnostics.md) | [provider-diagnostics](../specs/provider-diagnostics.md) | — |
| [Delegated tasks and messages between Sessions](session-delegation.md) | [session-delegation](../specs/session-delegation.md) | [GEN-70](https://linear.app/gencberke/issue/GEN-70), [GEN-302](https://linear.app/gencberke/issue/GEN-302) |
| [Session search](session-search.md) | [session-search](../specs/session-search.md) | — |
| [Visual replies in chat](visual-replies.md) | [visual-replies](../specs/visual-replies.md) | [GEN-371](https://linear.app/gencberke/issue/GEN-371), [GEN-38](https://linear.app/gencberke/issue/GEN-38) |

## Records retired on 2026-12-12

- [M2 delivery snapshot](m2-delivery-2026-12-09.md) preserves the December 9
  install, checks, skipped cases, earlier progress notes and backup location.
  Later evidence belongs to the linked issues and the source tested.
- [First release](release-0.1.0.md) records the rename, packaging choices and
  [GEN-28](https://linear.app/gencberke/issue/GEN-28). For current packaging
  use the [command map](../README.md#development-commands) and package script.
- [Pre-M2 hardening](structure-revision.md) preserves the measurements and
  reviews for [GEN-62](https://linear.app/gencberke/issue/GEN-62),
  [GEN-148](https://linear.app/gencberke/issue/GEN-148) and
  [GEN-187](https://linear.app/gencberke/issue/GEN-187). The last issue's
  later evidence belongs to its own revision. Use [testing](../testing.md)
  and [architecture](../architecture.md#planned-structure-changes) for current work.

## Plans archived 2026-12-07

- [M1 closeout](m1-closeout-2026-12-07.md): the agreed order for connecting,
  packaging and accepting M1, its starting gaps and the 2026-11-20 review.
  GEN-29 closed on 2026-11-29; the [release plan](release-0.1.0.md)
  and [hardening plan](structure-revision.md) carry what followed.
- [One-session work consolidated before M2](pre-m2-chat-runtime-panel-2026-12-07.md):
  runtime lifetime, timeline, changed files, Files panel and parallel
  Sessions, with their reviews and checks (D-62). GEN-245 closed on
  2026-12-05; behavior is in the
  [runtime lifetime](../specs/provider-runtime-lifetime.md),
  [changed files](../specs/turn-changes.md) and
  [workspace files](../specs/workspace-files.md) specs.

## Plan archived 2026-11-28

- [Paged history delivery brief](paged-history-brief.md): the original paging assignment, preview limits and verification matrix. The current behavior and read seam are in the [paging spec](../specs/paged-history.md) and [contract](../specs/paged-history-contract.md).

## Plans archived 2026-11-21

- [History text and recovery](history-recovery-2026-11-21.md): GEN-13 findings,
  original assignment and links to the verified results for all four fixes.

## Earlier UI baselines and comparisons

- [UI comparisons before the GEN-130 baseline](ui-implementation-checkpoint-before-gen-130.md):
  dated fixture/app comparisons and their original limits. The approved
  revision is in the [current checkpoint](../design/ui-implementation-checkpoint.md).
- [Mock-first fixture register](mock-first-baseline.md) and
  [pilot calibration](mock-first-calibration.md): the earlier provisional
  baseline and mock/real captures.

## Plans archived 2026-11-20

Finished or superseded plans from the M1 work, kept with their original context:

- [Claude engine](claude-engine-2026-11-20.md) (result: GEN-15).
- [M1 investigations](m1-investigations-2026-11-20.md) (GEN-14 done; packaging is GEN-28).
- [UI system and design acceptance](ui-system-acceptance-2026-11-20.md) (superseded by GEN-130).
- [Session work controls](session-work-controls-2026-11-20.md) (GEN-19 built).
- [Orca reference captures](orca-screenshot-brief-2026-11-20.md).
- [Engine checks](engine-checks-2026-11-16.md), archived 2026-11-16 (GEN-64/61).

## Tracking before Linear

Task tracking moved to Linear on 2026-11-15 ([tracking](../workflows/tracking.md)).
These snapshots keep the last repo-tracked state; the
[old identifier map](../backlog.md#old-identifiers) translates their codes.

- [Open work snapshot](backlog-2026-11-15.md): the former backlog.
- [Journey board live sections](journey-board-2026-11-15.md): recovery table,
  engine slice states and the owner's numbered review queue.
- [Status snapshot](status-2026-11-15.md): the last long-form handoff.
- [Linear transition record](linear-transition-2026-11-15.md): ownership mapping,
  playground and connection verification.
- [Architecture recovery plan](architecture-recovery-2026-11-15.md): how the
  working foundation was rebuilt and consolidated (steps A0–A5), the library
  trials and the disposition of every old worktree. Completed 2026-11-15.
- [assistant-ui viewport trial](assistant-ui-trial.md): the rejected scroll
  library trial, copied from its worktree before retirement.
- [Vercel frontend tools assessment](vercel-frontend-findings-2026-11-14.md):
  research written on `main` against an older checkout, so some of its source
  links are stale. What was taken from it: the short UI rules in
  [AGENTS](../../AGENTS.md), the [focused UI review](../workflows/ui-review.md)
  guide and the opt-in [UI tooling](../workflows/ui-tooling.md). Its other
  recommendations were not adopted.

## Superseded development assignments

- [Mock-first M1 run](mock-first-m1-run.md): original D-40 assignment, choices,
  evidence and permissions; superseded by D-42, with no renewed run authority.
- [Original post-M1 architecture proposal](architecture-transition-proposal-2026-11-14.md):
  preserves the initial analysis and sequencing. The current
  [two-stage recovery plan](architecture-recovery-2026-11-15.md) replaces it.

## Accepted packages and coordination

| Record | Current successor / retained evidence |
| --- | --- |
| [Queue decision pilot](queue-decisions-2026-11-16.md) | [Architecture boundary](../architecture.md#queue-decision-boundary), [GEN-60 checks](../journeys.md#gen-60-queue-decision-boundary); worktree implementation verified, main integration recorded in Linear. |
| [Walking skeleton delivery](walking-skeleton-brief.md) | [Session lifecycle](../specs/session-lifecycle.md); A1–A6, review corrections and native runner origin. |
| [First Codex delivery](first-codex-brief.md) | [Codex](../specs/codex.md); C/L, R1–R4, discovery overlap and platform evidence. |
| [Durable history delivery](durable-history-brief.md) | [Durable history](../specs/durable-history.md); H1–H6 and H-R1 terminal Item correction. |
| [Session foundation delivery](session-foundation-brief.md) | Session lifecycle/history; N1–N6, migration and proportional-cost evidence. |
| [Continuation delivery](session-continuation-brief.md) | [Continuation](../specs/session-continuation.md); T/LT, version policy, recovery and live ledger. Header's “active” status is historical; final acceptance closed the package. |
| [Projects and Sessions delivery](projects-and-sessions-brief.md) | [Projects and Sessions](../specs/projects-and-sessions.md); PJ/migration and actual folder-picker follow-up. |
| [Focus delivery](ui-focus-brief.md) | [Testing F1–F6](../testing-native.md#physical-fixture-acceptance-still-required), backlog U-03; accepted bounded palette fix, broader physical-input debt remains. |
| [Overnight coordination](overnight-2026-11-12.md) | Closed one-night assignment and authority, not permission to resume work or commit. |
| [Previous status/handoffs](coordination-2026-11-13.md) | Current [status](../status.md); preserves prior package checkpoints and handoff history. |
| [UI alignment report](ui-alignment-2026-11-13.md) | Current [parity checkpoint](../design/ui-implementation-checkpoint.md); functional observations do not override owner's rejection. |
| [UI design answers and original map](ui-design-answers-2026-11-13.md) | Current [surface designs](../design/surfaces.md) and [Orca reference](../reference/orca-screens.md). Later answer 20 supersedes provider brand color; title-less center header remains agreed. |
| [Previous UI backlog](ui-backlog-2026-11-13.md) | All retained work is now in [backlog](../backlog.md), U-01–26 and parity IDs. |
| [Testing record through hardening](testing-evidence-2026-11-13.md) | Current [testing policy](../testing.md). Contains exact hardening build hash, 48-case broad pass plus focused PJ6, causal live LT2, negative checks and failed aggregate/static attempts. |

## Review disposition

The original reviews remain [2026-11-12](independent-review-2026-11-12.md) and
[2026-11-13](independent-review-2026-11-13.md). Their “open unless fixed” / “remove
resolved rows” instructions are historical. The following mapping prevents
archival from losing work; current open states live only in backlog/checkpoint.

| Original IDs | Disposition at the 2026-11-13 documentation/source audit |
| --- | --- |
| Nov 12 #1, #2, #3, #8 | Addressed by accepted foundation: entity writes, removal of unused stored events/effects, multi-Session state and fragments. Foundation evidence above. Full detail loading remains a separate ENG-2 issue. |
| Nov 12 #4, #5, #6 | Addressed by continuation/hardening: warned versions, owned runtime recovery, nonblocking activity notices and bounded command output. Blocking unsupported requests and single-frame limits remain current Codex constraints. |
| Nov 12 #7, #12, #14 | Recorded fixed: provider-owned approval subject, meaningful H4 ownership assertion and live case selector. Original review/test records preserve the evidence. |
| Nov 12 #9 | Hot-path whole-system scanning removed in current source; cleanup still scans. Do not claim all process scanning disappeared. |
| Nov 12 #10 | Retained as ENG-PLATFORM: macOS/private interfaces and long loop maintenance are not completely resolved. |
| Nov 12 #11, #13 | Retained as TEST-COLD and TEST-PRODUCTION. Later passing runs did not establish a flaky failure cause or ordinary-binary coverage. |
| Nov 12 plan findings | 1a/1b dependency split delivered. Claude/packaging investigations remain queued; settings/instances and later-group gates remain in roadmap. |
| Nov 13 UI-1–5 | Relevant fixes present in dirty source; current native verification still required. Never closed solely by this documentation audit. |
| Nov 13 UI-6, PAR-1–4, TEST-6 | Transferred to backlog/checkpoint; PAR-2 reconciles the review with the owner's title-less header decision. |
| Nov 13 ENG-1, TEST-1–5 | Recorded addressed by engine hardening; exact positive/negative and live evidence in the testing record above. |
| Nov 13 ENG-2 | Open; paging draft does not close it or authorize retention changes. |

## Superseded milestone specifications

These preserve the original accepted package and its acceptance matrix. Current
specs integrate the surviving guarantees without their obsolete one-Turn/in-memory
limits: [spec index](../specs/README.md).

- [Walking skeleton](specs/walking-skeleton.md) → current Session lifecycle, A cases.
- [First Codex Turn](specs/first-codex-turn.md) → current Codex, C/L cases.
- [Durable history first subset](specs/durable-history.md) → current durable history, H cases.
- [Session foundation](specs/session-foundation.md) → current lifecycle/history, N cases.

## Documentation migration verification

2026-11-13: owner authorized the shared-memory restructuring and Obsidian project
card. Current source was compared with the documents, original records preserved,
open work transferred and the design review protocol made harness-independent.

- **Preservation:** all 19 archived source bodies match their pre-migration
  working-tree copies byte-for-byte after the historical notice. Six upstream
  reference copies are unchanged. All 258 snapshotted application, crate and test
  source files retain their pre-migration hashes. This comparison starts from the
  existing dirty tree at HEAD `eb2881137f8ddc165c1435f952f896451b7ca773`, not a
  claim that the checkout matched that commit. Decisions and original acceptance
  matrices remain available; current specs carry their surviving obligations.
- **Structure/tooling:** `pnpm docs:check` passed for 45 owned documents. Node
  syntax, focused ESLint/Prettier and whitespace checks passed. Temporary fixtures
  confirmed that broken links, unreachable current documents and completed plans
  left under `plans/` fail; valid navigation and queued plans pass.
- **Fresh context:** a read-only agent given only the repo path and a continuation
  question correctly identified the engine/UI next steps, draft/authorization
  gates, source-versus-observed-versus-approved boundaries, owner decisions and
  shared path ownership. It used no chat history or vault. Its finding about
  unsupported-control omissions was reconciled with D-32: omit without separate
  advance permission, list the omission for the owner's parity acceptance. The
  focused recheck found no remaining contradiction.
- **Obsidian:** the optional `projects/sphyrna/sphyrna.md` card was created and
  linked from the vault's Projects index. Its repo links resolve; it duplicates
  no technical status and is not required for continuation.

This verifies the documentation migration, not product behavior, visual parity,
every historical requirement exhaustively, or a separate harness's actual startup
configuration. Native, engine and live-provider acceptance were not rerun for this
documentation/tooling change. Moving a record does not change its original result;
no product code was changed and no commit was made in this task.

## Later documentation handoffs

The following handoffs moved from status during startup simplification; they
record completed work, not current assignments.

- **2026-11-13 — development workflow updated (D-36).** Engine/UI/integration
  responsibilities can share one session or be split across any models. Shared
  features close on affected combined behavior and parity evidence. Tests are
  selected by impact; no automatic full suite per feature or duplicated aggregate
  run. This updates work organization, not product scope or acceptance results.
  Documentation navigation and consistency checks passed; no app run was needed.

- **2026-11-13 — documentation system migration completed.** Current rules,
  draft plans, open work and historical evidence now have separate homes in the
  [map](../README.md). Existing decisions and original records were preserved; the
  [backlog](../backlog.md) carries residuals without promoting source fixes to runtime
  acceptance. The optional Obsidian project card links to the repo. Navigation,
  tooling and preservation checks passed. A fresh-context agent identified the
  safe engine/UI continuation from the repo alone; its one reported ambiguity
  was clarified and rechecked against D-32. See [migration evidence](../archive/README.md#documentation-migration-verification)
  for limits. No product code, current behavior acceptance or commit changed.
  Earlier coordination is in the [archived handoff record](../archive/coordination-2026-11-13.md).

## Startup simplification verification

2026-11-13: owner requested a shorter task-directed reading path while preserving
the document structure, decisions, open work and working practices.

- **Reading load:** the four previous common entry documents contained 3,650
  whitespace-delimited words (AGENTS 812, status 569, working agreement 1,604,
  map 665). The mandatory common start is now AGENTS + status: 634 + 234 = 868
  words, 76.2% less. Relevant task/spec/design reading is additional; this is a
  document-word comparison, not a token, runtime or comprehension benchmark.
  Working agreement is 625 words; the map is 315. Testing policy went from 4,828
  to 706 words, with execution detail in [native testing](../testing-native.md).
- **Preservation:** all 17 operational/evidence sections of the prior testing
  page remain in the new guide (whitespace-normalized body comparison). Its two
  general policy sections were condensed and semantically checked. Decisions,
  roadmap, product, glossary, current specs and historical bodies match the start
  of this change; backlog differs only in the F1–F6 navigation link. Old status
  handoffs remain immediately above. The 276 snapshotted app/crate/test/script
  and harness-adapter files are unchanged.
- **Checks:** documentation navigation passed for 46 owned documents; whitespace
  checks passed. A fresh read-only agent, without conversation/vault access,
  correctly handled current readiness, solo engine+UI delivery, two same-model
  sessions with a changed contract, and a small sidebar parity correction. It
  identified required ownership/assembly, impact-based checks and the missing
  approved visual baseline. It did not need archive bodies or the detailed
  native operations guide to answer those planning questions.

This confirms the reading paths and these continuation scenarios. It does not
verify actual harness startup/loading, runtime behavior or owner visual acceptance.
No application/provider run, product-code change or commit was made in this task.
