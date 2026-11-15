# Architecture recovery and M1 integration

Status: active. Owner-approved direction and planning/preservation assignment,
2026-11-14 ([D-42](../decisions.md#d-42-real-application-first-development-and-two-stage-recovery)).
Completion owner: coordinating Codex session. This replaces the post-M1-only
proposal and the mock-first execution assignment; their original records remain
in the [archive](../archive/README.md).

> **Tracking moved to Linear on 2026-11-15.** This file is the technical record
> of the foundation cleanup, not a task list. Its steps are finished: the work
> is committed and the old worktrees were retired on 2026-11-15 ([GEN-8](https://linear.app/gencberke/issue/GEN-8)). What
> remains is tracked as issues: the owner's acceptance of the history and
> Changes results [GEN-11](https://linear.app/gencberke/issue/GEN-11) and [GEN-12](https://linear.app/gencberke/issue/GEN-12), the independent code review [GEN-13](https://linear.app/gencberke/issue/GEN-13) and
> the failing app tests [GEN-52](https://linear.app/gencberke/issue/GEN-52). The remaining M1 features are the issues in
> the "M1 — Daily use" milestone ([roadmap](../roadmap.md#remaining-m1-work)).
> Step codes below (A0–A5, Stage A/B) are kept as written; the
> [old identifier map](../backlog.md#old-identifiers) translates them. This
> plan is archived once its lasting guidance (part ownership, library selection,
> M1 feature boundaries, invariants) has a permanent home: [GEN-54](https://linear.app/gencberke/issue/GEN-54).

## Goal and current boundary

Develop one real application against fixture design references, reuse suitable
libraries, and bring useful prepared work into one authoritative checkout.
Keep Rust, Tauri, React, SQLite, existing composites/tokens and delivered behavior.
The owner should be able to see the current working flow, its gap and next
completion boundary without reconstructing chats or test counts.

Two stages:

| Stage | Timing | Observable result |
| --- | --- | --- |
| A — Recover a working foundation | Now, before expanding remaining M1 features | Prepared history is assembled and verified in the real app; development scenarios are repeatable; useful source is consolidated and old worktrees are retired safely. |
| B — Finish M1 through narrow boundaries | After A, feature by feature during M1 | Claude, controls, checkpoints/diffs and daily-use features extend explicit owners and close as real native flows. Broader optimization is selected only from measurements. |

Neither stage waits for R7 packaging/owner acceptance to begin. Stage A is not
M1 delivery. The [roadmap](../roadmap.md) and [journey record](../journeys.md) retain
all remaining M1 obligations; D-41 still defers exact Revert and Session-to-Project
move. A file-tree candidate does not add a repository explorer to M1.

A2 was explicitly assigned by the owner after A0/A1: integrate the preserved
engine/UI and run the first history/message flow in the real native app. Root
owns integration, contracts, fixes and the sole native runner; bounded test
ownership is in the issue's current summary. Use disposable stores/workspaces and a scripted external
Codex process, retaining the actual adapter/engine. Preserve the current recovery
docs and old worktrees. No live-model, A3 dependency substitution, cleanup, Git
commit/publication or packaging authority is implied.

## Progress and next action

| Step | State | Completion evidence or next boundary |
| --- | --- | --- |
| A0 — Preserve and inventory | Source/evidence preservation completed; cleanup not started | 26 non-main worktrees captured, including 365 dirty paths; named refs bundled, archive readback and source stability verified. Main planning inputs preserved separately. See preservation records below. |
| A1 — Reconcile prepared source | Read-only source map completed; no integration | Mapped 26 engine and 79 UI changes, shared generated-contract file and eight host read commands. Engine Rust wire additions are authoritative. First integration slice and checks are selected below. |
| A2 — Exercise the assembled path early | Complete for the selected first flow | Engine/host/UI are assembled in the current checkout. Native latest-three/older-read/message/restart and adjacent main/Stop pass; affected visual comparison is scoped. Full paging remains A4. |
| A3 — Replace justified generic UI work | Selected trials and current Changes connected; owner review pending | assistant-ui viewport rejected; Pierre provider-card trial and D-43 current-workspace panel pass selected native cases. Quiet composer remains. Broader history adoption/performance gates remain A4. |
| A4 — Close the foundation | Technical completion verified; owner acceptance pending | All 15 assembled PH1–PH9 native cases and affected engine/controller checks pass on the recorded source. Nested/repeated traversal, actual resync, near-budget Retry, live revisions, full retained Copy, migration/restart and resource measurement are covered. Pending references, physical-input/motion timing and owner acceptance remain explicit. |
| A5 — Consolidate and retire worktrees | Complete, 2026-11-15 ([GEN-8](https://linear.app/gencberke/issue/GEN-8)) | Nothing remained to port; the UI tooling branch is in this checkout ([GEN-9](https://linear.app/gencberke/issue/GEN-9)). Every tree has a disposition below and a verified archive. All 27 non-main worktrees were removed after the work was committed; branches are kept. |
| B — Remaining M1 integrations | Queued behind A's working foundation | Ordered feature slices below; each closes before its dependent slice expands. |

### Preservation records

- Main planning inputs, initial diff/HEAD and 419 non-document source hashes:
  [input archive](../../artifacts/recovery/2026-11-14-plan-input/input-sha256.json).
- Non-main worktrees:
  [preservation manifest](../../artifacts/recovery/2026-11-14-worktree-preservation/manifest.json).
  About 61 MB compressed; 1,672 archive members, exact dirty bytes/deletions/modes,
  binary patches, selected ignored evidence and a verified named-refs bundle.
- All 26 captured HEADs are reachable from named refs, including both paging
  checkpoints. Before/after source status and dirty-file hashes matched.
- The completion owner's independent [archive readback](../../artifacts/recovery/2026-11-14-worktree-preservation/root-verification.json)
  verified all 1,672 members' hashes/modes, 27 archive files and the refs bundle.
- Build caches, dependency contents and unselected ignored files are excluded;
  dependency symlinks are stored without dereferencing. The manifest lists
  limitations. Source preservation is not a worktree-removal or product pass.
- These artifacts are local and ignored by Git. Transfer them before relocating
  the authoritative checkout; a document link alone does not transfer evidence.

## Real application and fixture development

The [journey workflow](../workflows/journey.md) owns the permanent method:
research → required fixture states → a small real connected flow → affected
behavior/visual verification → close. There is no mandatory mock breadth/depth
or mock-acceptance gate.

Reuse the current AppShell, fixture gallery, composites, pure presentation mapping,
source ports and application-lifetime connection. Narrow SessionController and
screen responsibilities where an actual feature needs it; do not build a second
empty shell or a generic plugin framework.

| Part | Owns |
| --- | --- |
| Application root | Source construction, connection, disposal and application lifetime |
| AppShell | Sidebar/center/right-panel layout and navigation presentation |
| Feature state/actions | Conversation/history, composer/attachments, settings/providers, changes; each subscribes to relevant data |
| Visual composite and fixture | Shared markup/tokens and fixed-data design states |
| Real source/host | Generated-contract transport; no invented product outcomes |
| Engine | Authoritative transitions, durable state, runtime/workspace ownership |

Fixtures are design previews, not simulated end-to-end products or proof of
provider/persistence behavior. Compare fixture and real native app at matching
state, viewport and theme. Existing approval/provisional-baseline and independent
design review rules remain in force; never edit a fixture to conceal a defect.

Stop expanding MockWorld as a parallel implementation of new product behavior.
Preserve its existing source/research/evidence and useful regression cases.
Move a useful case to the real native path or a narrow boundary test when its
feature changes; retire obsolete simulation only after its obligations are
accounted for. Actual mock code still exists and retains strict isolation.

Use the existing acceptance host/scripted peers as the basis for a repeatable
native development entry with disposable data. UI, Tauri, engine, SQLite and the
production adapter remain real; only the external provider process is scripted.
Expose selected scenarios and failure controls without a second domain state
machine. Ordinary development must retain production data paths and behavior.
This path never overlaps native acceptance and does not establish installed-CLI
compatibility; live gates remain explicit and bounded.

## Library selection

A3 is now explicitly assigned: first compare the preserved assistant-ui viewport
candidate with the assembled application, show removed versus retained/adaptor
responsibility and verify preserved behavior; then assess the diff candidate as
the next bounded slice. No engine/schema changes, live-provider calls, worktree
removal or Git publication are part of this assignment. Preserve A2 inputs at
`artifacts/recovery/2026-11-14-a3-assistant-ui/before-source.json`. Selected checks:
same native chat-scroll flow before/after (follow, reader, Jump, continuation,
Stop/draft), real paging smoke, affected visuals and real-entry bundle size.
Record failed behavior rather than weakening the comparison to adopt a library.

Investigate a suitable maintained library before writing generic UI machinery.
Prefer headless APIs or documented theme/rendering hooks that preserve Sphyrna's
visual contract. Reuse Radix/cmdk/react-markdown where they already fit.

| Need | First candidate / evidence | Selection boundary |
| --- | --- | --- |
| Chat viewport/follow/prepend | Existing SessionView; assistant-ui trial rejected | A4 verifies prepend/delayed hydration, nested resync and repeated eviction with one shared scroll/anchor owner. No-op restoration, pending reader events, display:contents geometry and automatic clamping are distinguished before page residency. |
| Long lists | [TanStack Virtual](https://tanstack.com/virtual/latest/docs/introduction) | Use where needed for actual viewport work; keep one owner of scroll/anchor behavior. Virtual DOM does not bound stored/read data. |
| Diff/code presentation | [Pierre Diffs](https://diffs.com/) | Pinned 1.6.4, Apache-2.0, connected in the provider-card trial below. Native small/large/Unicode/copy/unavailable and scoped comparison pass. No complete Changes/parser/paging replacement is claimed. |
| File-tree interaction | [Headless Tree](https://headless-tree.lukasbach.com/) | Candidate for an in-scope tree when needed; own markup. Virtualization is separate. Registry inspected: 1.8.0, MIT; not installed/selected. |
| Resizable panels | [react-resizable-panels](https://react-resizable-panels.vercel.app/) | Replace custom resize behavior only if the integration removes meaningful maintenance. Registry inspected: 4.22.1, MIT; not installed/selected. |
| Streaming Markdown | Existing react-markdown; [Streamdown](https://streamdown.ai/docs) if a named gap remains | Preserve normal Markdown, file links, copy and design semantics; no giant-message rendering project. |

Official documentation/registry inspected on 2026-11-14. This table is a shortlist,
not dependency adoption. Record each decision in this plan, not a new plan:

- exact version/license and maintenance/React/native-WebKit compatibility;
- which custom responsibility/files disappear and what adapter code is added;
- fit with canonical engine data, partial history, controls and required states;
- supported token/theming hooks and real-entry bundle impact;
- one representative native success and relevant failure/large-input case;
- decision: adopt, reject or defer, with reason and retained evidence.

Routine compatible choices stay with the implementation owner; unresolved
material weight, cost/licensing or product/design changes follow the existing
working agreement. No blanket ban on useful libraries and no automatic adoption
based only on popularity. The engine remains authoritative; a UI library must
not introduce a competing durable queue, provider lifetime or outcome store.

### A3 viewport evaluation — closed without adoption

The owner assigned the assembled comparison on 2026-11-14. The public
`@assistant-ui/store/client` controller at pinned 0.3.23 (MIT, React 18/19 peer)
was adapted and run in the real native application. Only the external Codex
process was scripted; UI, Tauri, engine and SQLite stayed real. Engine/schema,
tokens, fixtures and provider/domain ownership did not change.

| Responsibility | Candidate result |
| --- | --- |
| Follow state, scroll-to-bottom and resize observer | Replaced by the public controller. |
| Turn/Item reader anchor and restore geometry | Removed experimentally, but not safely replaceable: the library retains an anchor only after prepend, with a missing-first-message fallback and no continuous nested hydration/resync anchor. |
| Paging triggers, visible Turn reporting, retention and latest/control reads | Still application code. Removing these would break bounded history ownership. |
| Added bridge | Controller lifetime/options/attach, stable message DOM identity and previous-first-message prepend notification. No message-store mirror or full React runtime. |
| Source and bundle | 90 product lines removed, 58 added: net −32 across two TSX files. Real entry JS +5,871 bytes; separately gzipped chunks +2,211. No CPU/RSS/startup claim. |

Native chat comparison reached streaming/following, reader-held settlement,
Jump, same-Session continuation, confirmed Stop, draft navigation and actual
file effect. Preservation fails at 40 px from the end: original/restored UI hides
Jump; the candidate shows it. The library's fixed 1 px threshold has no public
threshold option; its content-inset API has different semantics. Retaining the
old policy and geometry would remove little meaningful maintenance and risk
competing scroll owners. Decision: **reject this viewport replacement**; do not
adopt the full runtime or a private API as a workaround.

A stronger real-page offset probe failed on both original and candidate:
the same existing reader Item moved from 88 to 45.75 CSS px after prepend and
hydration (42.25 px drift). This is a newly measured A4 gap, not a regression
introduced or fixed by the library. The original A2 smoke proved reachability,
not pixel-stable anchors. Preserve the failed probe in the local artifact;
do not replace the existing smoke or claim its pass closes anchor stability.

Exact source copies/patches, bundle manifests and all native attempts are in
[A3 evidence](../../artifacts/recovery/2026-11-14-a3-assistant-ui/native-runs.json).
The [journey record](../journeys.md#a3-assistant-ui-comparison-and-diff-candidate) owns
run identities, pictures, independent comparison and remaining obligations.
All 95 assembled A2 product paths, package manifest and lockfile are restored
byte-for-byte. Only the reusable chat-scroll test/registration and owning docs
remain changed by A3; no dependency remains installed in the application.

### A3 next slice — real diff-body evaluation

Owner assigned this slice on 2026-11-14, together with removal of the verbose
composer explanations (D-43). Root owns UI/test/dependency writes and the sole
native runner. The provider-card trial is separate from the next real current
uncommitted Changes query/panel; it does not close that feature. No per-Turn
rollup, checkpoint integration, branch/init/commit actions, live providers or
worktree cleanup are part of this slice.

Read-only source/official API research selected **Pierre Diffs 1.6.4 as a trial
candidate**, not an adopted dependency. It is Apache-2.0, with React/DOM peers
18.3.1 or 19, compatible with this app's React 19.3.1. Its registry unpacked
size is not a browser-bundle measurement. Primary references:
[parser API](https://unpkg.com/@pierre/diffs@1.6.4/dist/utils/parsePatchFiles.d.ts),
[React API](https://diffs.com/docs#react-api-shared-props),
[styling](https://diffs.com/docs#styling), [workers](https://diffs.com/docs#worker-pool).

The first trial replaces only the body inside a real provider FileChangeCard:
keep disclosure, counts, loading/retry and Copy diff. Use the documented
`FileDiff` unified/wrap rendering; normalize provider patch headers at the
boundary, use the JS highlighter initially, and avoid custom gutter/worker/WASM
changes. Bind Shadow DOM CSS variables to existing tokens. Test in actual WebKit;
neither React compatibility nor T3's patched older Pierre usage proves it works.

`parsePatchFiles` takes a complete patch string. Its partial-diff metadata means
patch hunks without full file context, not incomplete transport chunks. The
current contract has diff text references, no canonical before/after bodies.
Do not read today's workspace as historical content or discard bounded/revision
ownership. The incremental `history-diff-parser` currently has no production
consumer; decide its fate after the viewer trial, without expanding it first.
`DiffLines` also serves Changes/Turn rollups and cannot disappear in this slice.

Checks selected before any adoption: reuse native add/update/delete assertions
(counts, hunk line numbers, source lines beginning `---`/`+++`, actual file
effects); then a multi-hunk roughly 10k-line/long-Unicode sample, malformed/read
failure and revision replacement, exact Copy diff clipboard, narrow/light/dark
and inner-versus-conversation scroll. Measure real-entry JS and inspect affected
fixture/app pairs independently. Virtualizing rows does not bound parsed text or
AST/cache memory. The initial provider-card trial is now connected and exercised
below; broader read-failure/revision and Changes-source gates remain open.

### A3 Pierre result — provider cards and quiet composer

Owner-assigned first slice (D-43), 2026-11-14. Pierre 1.6.4's public root/React
APIs now render provider FileChangeCard bodies on the real application. The
existing file headers/counts/disclosure and Copy diff serializer are retained.
The external provider alone is scripted; the host, adapter, SQLite, bounded
history readers and UI are real. No production engine/contract or checkpoint/Git
command path was added.

| Responsibility | Actual change |
| --- | --- |
| File-card line/gutter/prefix/wrap drawing | Delegated to Pierre; card no longer calls the custom DiffLines renderer. |
| File-local row window and sizing | Pierre Virtualizer/FileDiff; no second conversation-scroll owner. A 10,003-row patch mounts 37 rows at the start and 38 at the end. |
| Added adapter | Existing presentation hunks → patch metadata, token skin, measured line height, separator label and version-specific public metadata/metrics normalization. No private import, library fork, worker or WASM change. |
| Still application-owned | Provider body projection/counts, exact diffText copy, canonical history/revisions/read budgets and errors. Old DiffLines remains for legacy Changes/Turn preview consumers; the incremental parser still has no production caller. |
| Removed normal chrome | Current work/Next turn/unavailable-steering paragraphs and duplicate Working activity line. Label-only frozen-option mapping is removed; Resume uses an explicit active flag. Stop/queue/receipts and meaningful transition feedback remain. |
| Source and bundle | +112 net TS/TSX lines including the pending error fixture (+100 excluding it); this trial does **not** reduce total product code. Real-entry JS +337,119 bytes, separately gzipped chunks +89,959. No CPU/RSS/startup claim. |

Native C2-file checks add/update/delete, exact old/new numbers across a hunk gap,
literal source prefixes `---`/`+++`, actual disk effects and all three Copy diff
outputs against the OS clipboard. Large input checks first/final hunk, an 11 KB
Unicode line, narrow wrapping, close/reopen and exact whole copied text. A
malformed provider body now reports Line diff unavailable instead of falsely
claiming no line changes. Fresh chat-scroll checks all four removed strings,
normal follow/reader/Jump, continuation, Stop/draft and file effect.

The first library images exposed double-painted alpha surfaces, native horizontal
scrollbar reservation and separator/padding differences; the token skin and
matching public metrics now preserve the observed small-card appearance. The
large case then exposed stock 50-row batch rounding hiding its final short hunk
at a stable maximum scroll position. Public one-row batches fix the observed
failure. Partial patch render offsets are also compacted without changing file
line coordinates, following the attributed T3 approach; compaction **alone**
did not fix the native tail failure. Failed attempts and exact limits remain on
the [journey record](../journeys.md#a3-pierre-provider-card-trial-and-composer-cleanup).

Decision: retain this bounded, uncommitted provider-card **trial for owner
review**. It is not a project-wide parser/Changes selection or closure of every
pre-adoption gate. Text-read failure and same-mounted-card revision replacement
remain unverified here; existing history gates and cache/large-input budgets are
not replaced by viewport virtualization. The next useful integration is the
read-only current uncommitted workspace query/panel under D-43, without Turn
scope/rollup or checkpoint capture. Its source contract must preserve dirty
staged state even when working bytes cancel the net HEAD difference.

### A3 current Changes — connected result

The owner assigned the current uncommitted workspace query/panel on 2026-11-14.
The [spec](../specs/workspace-changes.md) defines the read semantics and explicit
limits; the [journey record](../journeys.md#a3-current-uncommitted-workspace-changes) owns
source/build identities, checks, images and remaining acceptance.

The engine authorizes the path from Session identity and calls a separate bounded
read in the existing Git crate, outside the state lock. No capture, index/ref
write, Git initialization or branch/commit product action is used. Generated
contracts feed a one-selected-Session cache, with stale-read fences and one
trailing refresh. Open/reopen, manual Refresh and terminal work refresh the data.
External edits are not continuously watched.

Real Changes reuses the file-header/disclosure/counts controls and the Pierre
body, with separate staged/unstaged entries and exact raw-patch Copy. The real
path no longer uses custom DiffLines; legacy checkpoint mock previews retain it.
Current Changes does not reduce total source size: the Git query and lifecycle
seam are new required behavior, not a claimed generic-renderer code reduction.

Selected disposable-Git/process/source and native app checks pass. Independent
comparison reports no introduced issue in the inspected light/dark/narrow
states; references are pending and owner acceptance is open. Configured
clean/process filters make the first preview unavailable; oversized files/patches
are listed without a line body or Copy. No full Git/live-provider/M1 gate closes.

## Stage A — recover the foundation

### A1 — Source and contract reconciliation

Starting identities (recheck before writes):

| Input | Identity | Actual boundary |
| --- | --- | --- |
| Pre-A2 authoritative checkout | codex/durable-history at 0fca238 plus recovery docs | Former v6/full-history path; A2 now adds the recorded dirty source assembly |
| Paging engine | a1c1e08; codex/r5-paging-runtime-pause | Reviewed isolated normalized storage, runtime/control/host preparation |
| Paging UI | 7f04f26; codex/r5-paging-consumer-pause | Reviewed isolated bounded source/controller/screens; output/diff gaps remain |
| Shared paging ancestor | d7caedb | Storage preparation; UI does not contain the complete engine runtime checkpoint |
| assistant-ui trial | b1d8a94 plus preserved dirty source | Narrow viewport candidate; overlaps paging screen/viewport files |

Compare actual diffs rather than replaying old assignments. Trace one message,
Stop, answer, history read and restart across contracts, host, engine and consumers.
Name the generated-contract writer. Preserve existing projection-before-commit
corrections and current controls independent from the loaded history window.
Record already-satisfied work and a bounded integration/check list here.

### A1 result and selected first slice

Read-only comparison completed on 2026-11-14:
[source/command/check map](../../artifacts/recovery/2026-11-14-integration-map/source-map.json).
The two prepared deltas change 26 engine and 79 UI files after their common
ancestor. Their only overlapping changed path is generated TypeScript, identical
in both snapshots. Their Rust contract sources differ: the engine adds epoch,
pending-question summaries and the EngineUpdate public projection. The UI tree
carries the matching generated TypeScript but older Rust. During assembly use
the engine Rust definitions, regenerate/check TypeScript, and verify consumers;
matching generated files alone are not a complete contract/build pass.

All eight real history-reader command names have definitions in the prepared
engine host. Source traces retain summary startup, independent bounded control
and page/text reads, and the projection-before-commit correction. These are
static observations, not IPC/native acceptance or a conflict-free merge claim.

Selected first product slice, executed under A2:

- Owner: coordinating session; sole generated-contract writer and native runner.
- Paths: the recorded engine/contracts/host delta, UI source ports/real-source,
  history/controller modules and their screen/composite consumers/tests. Preserve
  current documentation rather than replaying older plan files. Bring only
  necessary legacy mock compatibility, with no new product simulation.
- Outcome: one disposable native build opens latest bounded history, sends and
  displays work, and preserves the existing interrupt path. Keep library
  substitutions and further M1 features separate from this first assembly.
- Quality/focused checks: contracts check, desktop typecheck, the four existing
  paged-controller/history-text suites named in the source map, then native
  ui-parity main and interrupt cases. Reuse isolated engine evidence only if
  relevant inputs match; changed storage/transition inputs require selected
  staged migration/recovery/rollback checks before cutover.
- Outcome: selected checks and the first native older-read/message/restart flow
  now pass; [A2 evidence](../journeys.md#a2-first-assembled-native-history-and-message-flow)
  records exact source, failures, captures and limits. Broader concurrent control,
  large output/diff, copy and PH1–PH9 obligations remain open.

### A2–A4 — Assemble, observe, then complete

Target the existing authoritative checkout for sequential integration. If an
isolated build/probe checkout is necessary, it is temporary with explicit transfer
and retirement, not another long-lived layer.

1. Assemble compatible engine/host/real-source/shared-consumer changes on a
   disposable native path. Verify source/contracts/binary identity. Get the
   smallest latest-history + live message path running before more abstractions.
2. Exercise history while work continues, Stop and pending answers, navigation
   and restart. Fix failures at their owning boundary; keep the failed evidence.
3. Evaluate the chat viewport substitution independently on this assembled UI;
   do not transplant its old full-Session screen patch unchanged. Evaluate the
   ready diff candidate before completing overlapping custom parser/render work.
4. Finish bounded large work/output/diff presentation, nested resync anchors,
   near-budget frozen/replacement views and exact whole-content/clipboard proof.
   Reuse recorded applicable checks; PH1–PH9 and affected real/visual obligations
   stay open until observed on the assembled implementation.
5. Narrow frontend or engine ownership only where needed for this foundation.
   Keep one connection and transition order. Separate structural relocation,
   library changes and persistence migration so each has intelligible evidence.

First owner-visible flow: open a long saved Session → load older work without
moving the reader → send/inspect output → Stop or answer as appropriate →
switch/reopen → restart and read the correct history. Show matching fixture/app
pictures and identify supported versus still-missing behavior.

Stage A closes when that foundation is real-behavior verified, its affected
visual comparisons/review are complete, useful prepared source has one authority,
and A5 has accounted for old worktrees. Owner visual acceptance remains distinct.
It does not require implementing Claude, attachments or all M1 features first.

### A4 first slice — preserve the reader during older-message loads

Owner assigned on 2026-11-14; root owns completion, SessionView and focused
native checks. Scope is only the reproduced prepend/hydration drift; no new
library, schema, engine read policy or A5 action is part of this slice.

The current native baseline reproduced an Item offset change of 88→61.75 CSS px.
Programmatic anchor restoration updated the stored scroll offset, but its scroll
event was processed as reader intent and enabled near-end following. SessionView
now ignores an event already accounted for by that restoration. Genuine changed
positions still update the reader/follow intent.

The strengthened real-app paging case now asserts the same Item/offset within
2 CSS px, waits for all mounted message bodies, and gates delivery of unmodified
real text responses for a UI-created long persisted message. Both stationary
reading and a different Item chosen while loading remain stable over eight
post-hydration frames. Existing latest/older/Jump/send/file/restart assertions stay.
The adjacent chat-scroll flow protects near-end/live follow, settlement while
reading, Jump, continuation, Stop and draft/navigation. Selected checks and
independent images pass; [evidence and limits](../journeys.md#a4-older-message-reading-position).

This closes the first observed ordinary-message drift, not all PH2/PH5 anchors.
Nested work expansion, eviction/resync, near-budget replacement, large bodies/
diff revisions, read failures and full PH1–PH9 remain A4. Approved references
are unchanged; owner acceptance, physical wheel/trackpad and motion timing stay
distinct. The original A3 42.25 px measurement remains historical evidence, not
the exact value or input sequence of this run.

### A4 large content — complete retained display and copy

The next owner-assigned slice verifies large ordinary messages and command
output in the real app. Root owns cache/consumer/peer/tests and assembled native
completion; a bounded implementer owns ToolDetailContent and its new pending
fixtures. Read-only T3/design investigations supply evidence, not code approval.

Current native evidence exposed two concrete gaps: command output had no Copy
control, and its retained 8 MiB value could not materialize inside the existing
16 MiB cache because both raw read ranges and the full string were retained.
The quiet output control reuses CopyButton. Completed message/output leases now
own the complete text while redundant read chunks retire; live bodies keep
append ranges. The existing budget, revision fences, Markdown and 8 MiB adapter
retention/drop-notice policy stay intact. No new library/parser/service/schema.

Selected native flows verify exact text/code/output hashes, head/middle/tail
reachability, full real clipboard, Unicode/GFM, narrow output and restart;
retained 8 MiB output plus its loss notice also copies exactly. Adjacent paging
and chat follow/Stop flows pass on the same build. A failed-before/passing-after
cache regression and 24 focused source checks protect completion, replacement,
live appends and release. Independent comparison covers final wide/narrow and
pending output fixture states; owner approval remains open.
[Exact results and limitations](../journeys.md#a4-large-messages-and-command-output).

This is selected large-body/clipboard evidence, not unrestricted giant Markdown
or complete PH3/PH4 acceptance. Multi-body near-budget frozen/replacement views,
nested/eviction/resync anchors, live-read/revision races, diff revisions and
RSS/CPU/startup measurement remain A4; A5 still follows the remaining foundation.

### A4 cold reads — recover from a temporary failure

Root owns engine/contracts, typed-error projection, native checks and completion.
The selected acceptance is an idle saved Session: a real external SQLite exclusive
lock makes a cold body or older-page read fail, validated messages/anchor remain,
Retry while locked fails honestly, release plus Retry restores the same scope
without relaunch, recovered content copies completely, then new work succeeds.
No backend response, domain event or database content is substituted.

The previous app mapped every SQL read error to `storageUnavailable`, permanently
latched storage failure and showed `[object Object]` for typed body rejections.
Read SQL errors now classify only SQLite BUSY/LOCKED as `readUnavailable`; other
SQL and data-validation failures retain the existing global policy. Consumers
use the established typed `message` projection. No schema/journaling/write-policy,
cache, provider or composite-layout change.

Selected engine checks cover all bounded history readers and preserve cold
corruption refusal; existing page/text checks cover retained data and request
release. The real native lock/Retry case verifies both scopes, no automatic loop,
eight-frame anchor offsets, complete UTF-8 rendering/clipboard, narrow controls
and subsequent Send. Adjacent paging rechecks the earlier anchor correction.
[Evidence, failed-before result and comparison](../journeys.md#a4-cold-history-read-failure-and-retry).
This does not close live append/resync failure races or the rest of A4.

### A4 completion run — 2026-11-14

The owner explicitly asks to continue until A4 is complete. Root owns combined
completion, the serial native runner, host/peer/controller/viewport and docs.
Bounded workers deliver the v8 native inspector, text pressure/file-refresh fixes
and headless real-store/resource evidence. Existing dirty work stays preserved;
A5/M1 expansion and Git publication are outside this run.

Completion checks: PH1 cold summaries/no history provider traffic; PH2 complete
nested/repeated traversal with measured cache/DOM and anchors; PH3 ordinary
huge Turn and retained output/copy; PH4 delayed body/page/diff revisions and
live append/trim; PH5 actual host broadcast lag, selection/draft/delete and
nested anchor resync; PH6 current full approval/Send/Stop on old history; PH7
cold restart/uncertainty/runtime cleanup; PH8 genuine migration/rollback/cold
corruption; PH9 actual decoded rows/bytes/index/read-write bounds plus host/
WebContent RSS/CPU/cache release. Source-fixed, native-verified, independent
appearance and owner/physical acceptance stay distinct. The confirmed M1
exclusion of a special hundred-page message renderer remains unchanged;
PH9's >cache body is measured through the actual bounded engine read path.

Observed 2026-11-15: all 15 native cases pass together on binary
`4e6fa20bd405b8132c9529901551c0ebb8d97750716a85652d8ac4e93c59362b`.
The [A4 completion record](../journeys.md#a4-foundation-completion) owns the
PH1–PH9 matrix, checks, resource limits, comparison and retained failed attempts;
[local manifest](../../artifacts/recovery/2026-11-14-a4-completion/final-source-and-checks.json)
pins the dirty source and evidence. This is technical completion, not invented
fixture approval, owner acceptance or a claim that process RSS equals cache size.
All bounded implementation workers released their paths; root owns closeout.
A5 is unstarted and separately assigned; no worktree is removed by A4.

### One checkout and worktree disposition

Inventory on 2026-11-14: 27 worktrees (main, 18 mock, 7 R5, one assistant-ui trial).
All HEADs except the two paging checkpoints are ancestors of the authoritative
checkout, but older trees still contain dirty source. An ancestor HEAD does not
prove dirty work is integrated; a different blob does not prove a missing feature.

Order:

1. Preserve main planning inputs, dirty source/untracked files, named refs and
   required ignored evidence before changing or removing any worktree (A0).
2. Reconcile the two paging checkpoints first, respecting their shared ancestor;
   integrate coherent useful changes and verify the assembled application.
3. Reassess the assistant-ui viewport patch on that UI. Adopt only justified
   parts; preserve rejected experiments and their findings outside the tree.
4. Classify older dirty changes as already integrated, superseded, retained
   reference, useful change to port, or unresolved. Port only the useful changes,
   with affected checks. Archive historical source; do not merge all old drafts.
5. Compare each candidate tree against its archive and current checkout. Review
   excluded ignored evidence and preserve anything still supporting a live claim.
   Account for active writers/processes, required manifests/captures and named
   refs. Then retire fully accounted-for old trees; paging/trial trees come last.

The destination is one daily development checkout. Keep useful history refs;
deleting a working directory need not delete its source history. No forced
removal, stash, reset or switching another session's checkout. No worktree is
currently declared removal-ready. Source bundles are not application-data backups.

#### Disposition record — 2026-11-15

Read-only verification on 2026-11-15, before any removal:

- The 2026-11-14 preservation archive is intact: all 26 tarballs and 1,670 listed
  members match their recorded hashes and the named-refs bundle verifies.
- All 26 archived trees still equal their capture (same HEAD, same dirty paths,
  same content hashes). No process has a working directory or open file in any
  of them.
- Every tree's commit is kept by a named branch. Two exist only locally and in
  the bundle: `codex/r5-paging-runtime-pause` (`a1c1e08`) and
  `codex/r5-paging-consumer-pause` (`7f04f26`). Keep both branches.

Every dirty file of every tree was compared with this checkout. Nothing remains
to port.

| Disposition | Trees |
| --- | --- |
| Already integrated (files identical here, or committed in history) | `mock-engine-final`, `mock-git`, `mock-research-core`, `mock-research-provider`, `mock-settings-integration`, `mock-attachment-integration`, `r5-provider-state`, `r5-queue-integration`, `r5-question-source` |
| Superseded drafts (this checkout holds a later form) | `mock-admission-checks`, `mock-attachments`, `mock-changes`, `mock-engine`, `mock-engine-assembled`, `mock-history`, `mock-provider-checks`, `mock-provider-integration`, `mock-providers`, `mock-queue`, `mock-revert-breadth`, `mock-settings`, `r5-codex-questions`, `r5-queue-source` |
| Paging preparation, assembled here | `r5-paging-engine`, `r5-paging-ui`. Their content is in this checkout's working tree; their review evidence is in archive tarballs 20 and 21. |
| Rejected trial, kept as reference | `assistant-ui-trial`. Its record is now [in the archive](../archive/assistant-ui-trial.md); nothing of it is in the product. |
| Ported on 2026-11-15 | `ui-dev-boost-cosmos-vercel`. The Cosmos previews and pattern checks are in this checkout; its uncommitted state is archived below. |

The comparison rests on identical files, committed blobs and line coverage of the
old drafts' additions. It did not rerun old tests.

Added preservation, 2026-11-15, under
`artifacts/recovery/2026-11-15-consolidation/` (local, ignored by Git, with a
`manifest.json` of sizes and hashes):

- the loose `/tmp/sphyrna-*` logs and small evidence folders that evidence
  records cite but that sit outside any worktree;
- the uncommitted state of the UI tooling worktree (file archive and patch);
- the docs tree as it was before the tracking rewrite, apart from the board and
  status sections already archived under [historical records](../archive/README.md).

After removal, evidence links in the [journey record](../journeys.md) that point
into `/tmp/sphyrna-r5-paging-engine` or `/tmp/sphyrna-r5-paging-ui` resolve
through tarballs 20 and 21, not on disk.

Removal, 2026-11-15: the owner approved deletion after a commit. The assembled
work was committed (`e98d3ff`, `2538c01`, `e3b5b62`, `b7710fd`), then all 27
non-main trees were removed with `git worktree remove`; no branch was deleted.
`git worktree list` shows only this checkout. The trees held about 39.8 GiB,
almost all build output. Unregistered folders under `/tmp` (research clones,
probes and build targets named `sphyrna-*`) were not part of this removal.

## Stage B — complete M1 through explicit owners

Use the [roadmap dependency order](../roadmap.md#m1-delivery-order) and current
journey gaps. No new mock implementation is a prerequisite.

| Slice | Boundary to establish before expanding it | Real completion |
| --- | --- | --- |
| Providers / Claude | Existing Provider trait/registry, instance-owned configuration, host composition; separate concrete test/process transport from production interface where required | Both providers' supported launch/follow-up/restart/approval/Stop flows; truthful identity/capabilities |
| Settings / composer / attachments | Feature-owned drafts/actions/subscriptions; one coordinated preparation → admission → association path | Saved preferences, failure/retry, real attachments/editor links and title-model behavior |
| Controls / questions | Current controls independent of history; narrow queue/question decisions and explicit accepted/uncertain outcomes | Provider-supported modes/steer/questions and queue/recovery behavior |
| Current workspace Changes | Dedicated read-only engine/host query and feature cache; keep provider terminal/settlement authority separate | Staged/unstaged/nonignored untracked state, external edits, honest failure/binary/large states and no index/HEAD/ref mutation. No per-Turn/checkpoint UI (D-43). |
| Combined M1 | Existing D-41 scope, pending designs/choices and installed-provider gates | Real first message → follow-up → restart/resume → file work/diff → further work on Codex and Claude, then delivery/owner gates |

Pilot engine decision extraction with one concrete command family. Give it only
needed inputs and return proposed changes/receipt/effects. Retain admission
revalidation, serialization, writer/schema and transition ordering initially.
Moving files or keeping broad parent State access is not ownership separation.
Keep provider I/O outside decision/SQL work and keep Tauri/UI out of the engine.

Do not combine these slices with a concurrency rewrite, WAL/readers, an event
bus/outbox framework, new OS ports, remote infrastructure or M2 features.
Broader modularization can continue during M1 when its next feature needs it;
unneeded structural or optimization work may remain after M1 without gating it.

## Invariants and check selection

Preserve atomic durable state/receipt commit, idempotency, commit/publication
order, sequence/epoch/revision fences, projection-failure rollback and no effects
after a failed transaction. Accepted command is not completed work.

Keep runtime, response permits, shutdown/recovery and workspace ownership truthful.
Cache absence proves neither deletion nor a terminal outcome. D-37 unfinished
content stays readable until relaunch; no silent eviction/persistence/truncation.
Saved history and receipts retain no-automatic-pruning rules. Preserve normal
Markdown, whole-reply copy and supported large-output/diff behavior.

Select checks by changed behavior under [testing](../testing.md): relevant
type/lint/contract checks supplement actual store/process/native flow evidence.
Use existing selectors; improve missing focused engine selection and manifests
when needed. Unknown coverage does not silently select zero checks. Preserve
failure cleanup, binary/source identity and exact applicable reused evidence.
No automatic aggregate after every slice; no passing part substitutes for the
assembled user flow.

Measure only named resource problems: startup/navigation scaling, stream IPC/CPU,
control latency, cache/buffer retention and renderer work. Distinguish encoded
bytes, retained content and process RSS. Record baseline/source/fixture/tools and
budgets before optimization; use paired samples and account for variance.
Try simpler redundant-work removal before concurrency/buffering redesign.
An unnecessary optimization may be rejected; a correctness obligation stays open.
No native performance benefit is claimed by structural changes or old Node probes.

## Pending owner choices and delivery gates

PC-01 remains provisional at 0b2c1e7; no fixture revision is approved by this plan.
The owner's review queue in Linear ([GEN-30](https://linear.app/gencberke/issue/GEN-30); see the [journey record](../journeys.md#owner-review-queue)) owns current visual
review. The original [choice alternatives/reversal register](../archive/mock-first-m1-run.md#provisional-choices-awaiting-the-owner)
is preserved; current disposition:

- PC-02, PC-05–08 and PC-10–14 remain provisional within their real feature scope.
  Provider facts and owner decisions must settle cancellation, modes, instance
  identity, version/catalog behavior, save/editor/log/intake and uncertain answers.
- PC-03/04 are deferred with Session-to-Project move. PC-09's window-close policy
  belongs to M2. None is a new M1 gate.
- R6 still means a verified M1 candidate; R7 still requires owner acceptance and
  authorized installable delivery. The new sequence grants no packaging authority.

## Ownership, review and handoff

The coordinating session owns this plan, assembled checks and documentation.
Assign bounded paths before product changes; serial transition/lifecycle and
generated-contract work has one writer. Parallel read-only research is optional.
Do not begin a dependent slice on separately passing preparation.

Report only: what works in the real app, what remains, any concrete blocker and
the next observable completion. Keep detailed evidence in the journey record,
not in a second status history.

- Implementation review: review required for the combined cutover; no code-review approval is claimed for
  the assembled product or the retained A3 test. The rejected candidate is not
  part of the current application. Independent visual comparison is separate.
- Prior proposal: author self-check at 04645bf, retained in the
  [historical proposal](../archive/architecture-transition-proposal-2026-11-14.md);
  it does not review this plan or a future assembled implementation.
- Current verification: [A2 first flow](../journeys.md#a2-first-assembled-native-history-and-message-flow),
  [A3 library comparison](../journeys.md#a3-assistant-ui-comparison-and-diff-candidate)
  and [current Changes](../journeys.md#a3-current-uncommitted-workspace-changes),
  plus [A4's first anchor fix](../journeys.md#a4-older-message-reading-position)
  and [selected large-content/copy](../journeys.md#a4-large-messages-and-command-output),
  plus [cold-read Retry](../journeys.md#a4-cold-history-read-failure-and-retry)
  and [A4 technical completion](../journeys.md#a4-foundation-completion).
  Fixture approval, physical-input/motion timing and owner acceptance remain separate.
- Next action: tracked in Linear; see the note at the top. No live-model,
  unattended M1, worktree-removal or Git publication authority is implied.
