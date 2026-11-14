# Open work

Current unresolved findings and retained delivery debt. [Status](status.md) owns
assignments; [roadmap](roadmap.md) and [inventory](reference/t3code-inventory.md)
own scope/order. Listing a task here does not authorize implementation.

Source audit: 2026-11-13, including the dirty working tree at HEAD `eb28811`. UI rows were updated after that day's first parity pass.
**Needs verification** means a relevant source change exists, not that a native
flow passed. Only observed evidence closes a behavior requirement; visual review
and owner acceptance are additional, separate gates. Historical findings remain
in the [archive](archive/README.md), with their dispositions indexed there.

## Current defects, decisions and verification

| ID | Owner / state | User outcome and next proof |
| --- | --- | --- |
| UI-1 / TEST-6 | UI — needs verification | Reconnecting while a conversation streams must recover without stale content or a broken timeline. Source keeps the old detail and the buffered events until the reread lands (`engine-connection.ts`). There is still no deterministic regression: forcing `resyncRequired` needs an acceptance-only host hook ([engine needs](design/engine-needs.md)). The detail-store notification check is not this race. |
| UI-2 | UI — partly verified | Sending a follow-up must preserve the reading position and not undo a Session switch made while sending. The 2026-11-13 parity main case asserts that the open timeline is not rebuilt by a follow-up. A switch during the send is not yet exercised. |
| UI-3 | UI — verified, visual pending | While the agent works, the owner can draft the next message without submitting it. The parity main case (2026-11-13) asserts an editable composer with Stop shown, and `composer-working-draft` was captured. Visual acceptance waits for the owner. |
| UI-4 | UI — partly verified | A saved approval receipt must show the command/file that was approved. The parity approval case asserts the subject and "Allow once" in the live receipt. Not checked after relaunch from history. |
| UI-5 | UI — partly verified | Switching Sessions keeps their unsent drafts separate. The parity main case asserts this across a switch. R1 adds a shared-controller late-first-send/navigation check; it passes and preserves the newer selection and draft. Native draft-switch behavior passes; forced native transport timing remains unexercised. No restart-persistent drafts are promised. |
| UI-6 | UI — decided, verified | The owner removed the Project count ([D-37](decisions.md#d-37-project-groups-recents-approval-options-and-launch-connection)). Groups show no count, as captured in the 2026-11-13 parity run; visual acceptance waits for the owner. |
| PAR-1 | Host — open | Check native window chrome against the design. The shell reserves traffic-light/header space but no overlay titlebar is configured; recorded as a host need in [engine needs](design/engine-needs.md#window). |
| PAR-2 — [board: J02](journeys.md) | Engine / UI — M1, needs spec | New projectless Sessions use app-managed per-Session workspaces without a folder picker; existing workspaces remain. Session-to-Project move is separately deferred under PAR-2-MOVE (D-41). Managed-workspace implementation is not claimed. |
| PAR-2-MOVE — [board: J02](journeys.md) | Engine / UI — owner-deferred beyond M1 | Move a Session into a new/existing Project, with root merge preview, explicit conflict choices, preserved identity/history and verified provider continuation after relocation. Retain the mock and research; do not start real integration until reassigned. Existing same-root promotion remains delivered behavior, without a new M1 promotion gate. See D-41 and [retained adoption scope](plans/mock-first-app.md#projectless-session-adoption). |
| PAR-3 | UI — partly verified | Display readable model labels in Session rows and Turn bars. Catalog labels show in the 2026-11-13 parity captures; a missing catalog still falls back to raw IDs. Relaunch without a provider is not verified. |
| PAR-4 | UI — source change, fixtures pending | Supported notices/actions use composites. Row and Project menus, the remove dialog, state notices, turn outcomes, approval option Details and open Connection details are composites with fixtures, but those fixtures are pending owner approval. The Project menu and the no-folder launch still have no fixture. |
| SETUP-AUTO — [board: J01](journeys.md) | Engine / UI — owner-agreed, needs spec | Automatic checks at startup and relevant settings changes, with explanation/retry on failure; no separate manual check for a ready provider (D-39). Update setup/launch behavior and preserve passive-check boundaries. Periodic checks or other T3 policies are not implied. |
| UI-PARITY — [board: all journeys](journeys.md) | UI — awaiting owner | The first pass ran on 2026-11-13; its [checkpoint](design/ui-implementation-checkpoint.md) and captures remain evidence for that build. Missing/disputed surfaces will be approved with connected mock journeys (D-39); the whole older walk-through is not a prerequisite. Preserve existing approved references and review pending fixtures. |
| ENG-2 — [board: J06](journeys.md) | Engine — technical draft; simplified visual pending | Long history should not force full startup/detail/receipt loading. Current code still loads it all. The owner rejected the broad preview; D-38 clarifies ordinary upward loading with a small top-edge indicator. Review the [replacement](design/paging-states.md) and reconcile technical drafts before [implementation](plans/paged-history-brief.md), then prove native behavior and measured reads/memory. The copy/body-navigation/render-index expansion is withdrawn; retention is unchanged. |
| ENG-PLATFORM | Engine — known limitation | Codex runtime ownership is macOS-only and relies on private process interfaces. The long adapter loop remains a maintenance concern from old review #10; do not report that entire finding closed or invent a cross-platform package. |
| TEST-COLD | Engine — unresolved observation | The durable-uncertainty engine test failed once after a clean build; later passes did not establish the cause. Error diagnostics were added. Reproduce/diagnose if it recurs; do not automatically dismiss a new failure as the old one. |
| TEST-PRODUCTION | Engine / packaging — unverified | The ordinary binary's default store, GUI-launch executable discovery, Cmd-Q/window-close paths lack recorded runtime coverage. Compilation and acceptance-only builds do not prove these. Actual folder-picker coverage exists and is not this gap. |
| TEST-LATE | Engine / tests — verification debt | A2's ignored-late-output check lacks a settle window in the retained evidence assessment. Confirm the assertion can observe an undesired late change before crediting it. |
| INVESTIGATIONS | Engine / owner — queued | [Claude protocol and installable app investigations](plans/m1-investigations.md) need a separate request. Prior engine reuse research is useful input, not delivery of these investigations. |

Sources for these IDs: [2026-11-13 review](archive/independent-review-2026-11-13.md),
[2026-11-12 review](archive/independent-review-2026-11-12.md), current source and
[recorded test limits](archive/testing-evidence-2026-11-13.md). Existing test records
are not fresh validation of uncommitted changes.

## Retained UI delivery debt

These items transfer the entire previous UI backlog. Many belong to later
milestones or await specs; their presence is not approval to build them now.
The [surface designs](design/surfaces.md) own intended appearance and
[engine needs](design/engine-needs.md) owns data/capability requirements.

| ID | Work retained | Dependency or remaining evidence |
| --- | --- | --- |
| U-01 | Syntax highlighting in code blocks/tool output | Decide the weighted dependency when real code use needs it; no new highlighter is authorized. |
| U-02 | File links open the chosen editor | CL11/X21 shell integration; current references/rendering alone do not open the editor. |
| U-03 | Physical hover and keyboard focus | Full [F1–F6](testing-native.md#physical-fixture-acceptance-still-required); preserve palette focus-return and bounded row observations without closing all surfaces. |
| U-04 | Broader native WebKit rendering | Existing skeleton/Codex captures cover a subset of U1. Inspect remaining U2 surfaces and keep owner approval separate. |
| U-05 | Broader U1 formatting | Untouched composites retain baseline formatting. No bulk formatting is part of a product slice. The last hardening's format failure is historical evidence, not a claim about every later edit. |
| U-06 | App motion setting | The gallery sets the existing motion override; actual appearance setting remains unwired. |
| U-07 | Composer file mentions | X17 later; no agreed file-mention design. |
| U-08 | Composer drop overlay, pasted-text pill and intake notices | Retained attachment-intake work; follow its owning capability/spec. |
| U-09 | Queue editing/reordering/pause, first-queued-message steer, sent-message recall | Queue/steer conversation-control spec first. Existing fixtures do not imply connected support. |
| U-10 | Narrow composer toolbar behavior | Tune approved label/icon/overflow behavior at real Session widths; model pill remains visible. |
| U-11 | Shared runtime mode set | D-7 spec needed. Four fixture modes are placeholders; current connected Codex policy is D-23. |
| U-12 | Session search and find within Session | O19 engine search/ranking/snippets and agreed within-Session design. Palette fixture results are not search implementation. |
| U-13 | Status resources and Keep awake | X16 resource usage moves from M3 to M2; Keep awake is R7/M2 (D-39). The visual concept exists; measurement, lifecycle and native shell behavior still need specs and evidence. M1 keeps settings access and working count. |
| U-14 | Sidebar width persistence and native window drag | Width resets on reload; real window dragging remains unverified. Related chrome work: PAR-1. |
| U-15 | Diff line comments | C2 line-comment spec/milestone, separate from M1 turn diffs. |
| U-16 | Exact Revert — owner-deferred beyond M1 | D-41 closes the C3 gate by deferral. Retain the mock and cost/recovery research for later reassignment: backup-first restore before the selected Turn, coherent workspace/provider/app history and partial-failure recovery. Current dialog copy remains incomplete. C1 checkpoints and C2 diffs stay in M1; an agent undo prompt is not exact Revert. |
| U-17 | Very large diff presentation | Existing file-level loading does not virtualize a long diff; validate at the owning checkpoint/diff slice. |
| U-18 | Right panel width persistence | Current shell fixture width resets on reload. |
| U-19 | Request to leave plan mode | Provider Request options and D-7/O8 spec; PlanCard alone does not settle approval behavior. |
| U-20 | Provider instance settings | P2/settings storage and setup spec; fixture listing/checking does not create instances. |
| U-21 | Automatic archiving settings | O20 triggers remain unspecified. |
| U-22 | Native notification permission | macOS integration remains unwired; follow the notification scope. |
| U-23 | Remaining shortcuts | Connected ⌘B/⌘N/⌘↑/⌘↓ exist; ⌘K, ⌘comma, ⌘1/⌘2 and Esc await owning domains. Changes-panel shortcut is fixture-only. |
| U-24 | Sphyrna commands in the slash menu | R8/M2, designed with Skills (D-39). Menu agreed; actual command set is not. Sample Plan/Model/Fork entries are not command-set approval. |
| U-25 | Native transparency/material | Switches/fixture surfaces exist; macOS material and contrast verification remain open. |
| U-26 | Color-theme setting and accent choice | Neutral/Warm/Cool gallery tokens exist; application setting is unwired and accent choice is later. |
| REF-CAPTURES | UI — queued | [Orca capture plan](plans/orca-screenshot-brief.md) has partial reference captures, not a completed task. Check existing coverage before any new capture work; screenshots do not authorize capabilities. |

## Closing an entry

Update the owning behavior/design document if needed, record the exact observed
result and revision, and move the closed finding's disposition into its delivery
record/archive index. Keep an open residual with its ID and owner. Removing a row
without evidence or transfer is not closure. A docs-only audit may correct stale
status wording but cannot manufacture runtime or visual acceptance.
