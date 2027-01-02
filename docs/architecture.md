# Architecture

Status: current implementation boundaries and target architecture. Exact behavior is settled per domain in [specs](specs/README.md); terms are defined in [glossary](glossary.md). Prior acceptance evidence is recorded in [testing](testing.md); this documentation update is not a fresh run.

Step 3 and the first Codex Turn are accepted under their specs (D-17 to D-23). The first bounded durable-history subset is implemented and accepted under [durable-history.md](specs/durable-history.md) (D-24/D-25). Session foundation and native Codex continuation are implemented; Project management is implemented and accepted in Group 2. Turn checkpoints measure each Turn's changed files ([changed files per Turn](specs/turn-changes.md)); Revert from a checkpoint remains a target. Acceptance state is recorded in their briefs. Workspace file changes persist independently of app history.

## Desktop application

Both desktop implementations use the Rust engine. The GPUI candidate
in [`apps/native`](../apps/native/src/main.rs) opens the engine in the same process
through [`bytebite-code-native-client`](../crates/bytebite-code-native-client/src/lib.rs).
See [native desktop ownership](reference/native-rust-ownership.md) for the
window, client, storage and platform boundaries and
[GPUI rendering](#live-layers-and-apple-metal-tuning-in-gpui) for redraws.

### Tauri desktop

Features use the real application and [pinned design references](design/ui-implementation-checkpoint.md). The foundation was rebuilt and consolidated
into one checkout in November 2026; the
[archived recovery plan](archive/architecture-recovery-2026-11-15.md) keeps that
record. Responsibilities are narrowed feature by feature as work touches each boundary;
the open changes are listed under
[planned structure changes](#planned-structure-changes). No broad refactor is
claimed.

The source has `SessionController`, `SessionControlState` and
`SessionHistoryState` under `src/app`, a `SessionSource` under `src/app-source`,
and the real composition root. `SessionScreen` composes shared composites including `AppShell`;
`real-source` owns Tauri connection and platform calls. Reuse the real
connection, shared composites and tokens.

Under `apps/desktop/src`, `app/` holds the controller, the feature flows and
their view stores; `app-source/` the source ports they call; `real-source/` the
Tauri implementation of those ports; `screens/` the mapping from contracts to
view types and the composition of panes; `components/` the composites with their
fixtures, and `components/ui/` the primitives; `lib/` small product-free code
(class names, clock, motion preference, shortcuts, deferred chunks);
`generated/` the Rust-generated contracts. Settings, Usage and the first run load
in their own chunks so the window's first paint does not wait for them.

Real development and acceptance use the native UI, host, engine and SQLite, with
only the external provider scripted when deterministic behavior is needed.
Fixture previews establish presentation, not connected behavior.

`index.html` and `fixtures.html` are separate Vite entries. The mock world is
retired (D-56): the browser mock entry, its native suite, `src/mock` and the
controller's and screen's mock-only branches were removed under
[GEN-173](https://linear.app/gencberke/issue/GEN-173). Source ports in
`app-source/` describe only what the real source implements. No per-capability
simulation fallback enters the real app. Historical mock evidence never proves
real persistence, connection races or process cleanup.

The engine owns authoritative domain state; the UI owns derived read caches and
interaction state. Commands report admission separately from completion, and
transport uncertainty remains distinct from rejection. Current control state is
independent of the visible historical page; reading a cached window must not
perform selection. Durable contracts remain Rust-generated. Platform operations
stay behind their boundary. Preserve ordering, recovery and data guarantees in
the affected specs while narrowing responsibilities around the one real
connection. Create the source outside screens so navigation and remounts do not
restart work; controllers retain selection, send ordering and drafts. Derived
caches never invent outcomes. Expose supported engine capabilities in the real UI. Record
missing capabilities in engine needs and track work through the
[issue policy](workflows/tracking.md#where-work-belongs).

### Parts and what they own

| Part | Owns |
| --- | --- |
| Application root | Source construction, connection, disposal and application lifetime |
| AppShell | Sidebar/center/right-panel layout and navigation presentation |
| Feature state/actions | Conversation/history, composer/attachments, settings/providers, changes; each subscribes to the data it needs |
| Visual composite and fixture | Shared markup/tokens and fixed-data design states |
| Real source/host | Generated-contract transport; no invented product outcomes |
| Engine | Authoritative transitions, durable state, runtime/workspace ownership |

Reuse the current AppShell, fixture gallery, composites, pure presentation
mapping, source ports and the application-lifetime connection. Narrow
`SessionController` and screen responsibilities where an actual feature needs
it; do not build a second empty shell or a generic plugin framework. Moving
files or keeping broad access to a parent state is not ownership separation.

### Windows page isolation

Cargo pins [Wry 0.57.2](../vendor/wry/Cargo.toml) from crates.io as a local
patch. In `src/webview2/mod.rs` the main-frame scripts and Wry IPC setup run
only in the top document. WebView2 otherwise installs them in every frame.
The [host and renderer checks](specs/visual-replies.md#invariants-and-failures)
also verify this boundary at startup. When upgrading, compare against the
published crate, retain both guards until upstream enforces them, review the
[notices](../THIRD_PARTY_NOTICES.md) and run both
[native cases](testing-native.md#windows-linked-pages).

### WebKit preview lifetime on macOS

In Wry's `src/wkwebview`, WebKit owns the registered URL scheme handler.
Wry drops its own reference after registration and frees the handler's ID
when WebKit releases the handler. A pending response owns a copy of the ID.
Keep this patch until upstream covers both lifetimes. When upgrading, repeat
opening and closing HTML and video previews and check the live handler and
ID counts after the views have gone away.

### Live layers and Apple Metal tuning in GPUI

*Approved by the owner on 1 January 2027 (GEN-410).* Cargo uses the published
GPUI 0.3.0 from `vendor/gpui` with one [patch](../vendor/gpui-live-layer.patch),
because GPUI can only show a new picture by drawing the whole window again. A
live layer is a flat list of glyphs that the window replaces in its last frame and
presents without drawing a view. The New session scene moves this way, eight
times a second. Any other drawing paints or replays the newest list, so both
ways show the same picture. When the window cannot take the list, the scene
notifies its view as before. Each moving surface computes its next grid on a
background worker. While it runs, ordinary redraws reuse the displayed grid.
If several ticks arrive together the surface skips to the latest one. A change
of picture or grid discards obsolete work before it can reach the window.

A scene gives each glyph its cell in the layer. About four of five stay as they
are from one step to the next, so `scene/cells.rs` finds the others and
`Window::change_live_layer` changes only these sprites in the last frame. The
layer records which tiles of the window each change touches and which ones its
sprites lie in. Nothing looks at the other glyphs again. When the glyphs of a
layer are not all in one texture, all of them are painted and compared as before.

The same patch closes two gaps of `ViewElement::cached`. A view that keeps its
last frame now also keeps its accessibility nodes, actions and focus, and its
window control hitboxes, so a screen reader or window manager does not turn
kept frames off. A shadow's blur radius means what it does in CSS. Upstream
hands it to the shader as the standard deviation, twice as soft and with
about twice the area to draw. `Scene::backdrop` names the color that most of a frame ends
up in and the quads that only paint it over itself.

On macOS, the window holds a stationary cursor's shape while the wheel moves
text beneath it. AppKit can otherwise regenerate the cursor image at each
text boundary. After 90 ms without another delta the window resolves the
current shape once, without repainting. Movement, clicks and drags still
take effect immediately.

When a whole frame is needed, the scene sorts runs of adjacent primitives
with the same drawing order and texture together. Ties retain paint order.
This also covers a cached background replayed while the sidebar scrolls.

The list in that patch applies wheel events to its latest scroll position,
including reversals between two frames. A conversation resumes following
at the measured live end. A row keeps its previous height while its text
is being parsed, and the list waits for the measurement before confirming
that edge, even when several scroll events arrive between frames.
When a reader scrolls away, the transcript pauses the growing reply
and keeps its layout for up to 256 KiB of source. The same text counts
against the shared limit for hidden tabs. The reply catches up on return
if the Turn is still active and its text continues the original.

Paging in either direction keeps the first visible message in place,
accounting for heading changes during prepaint. A forward read can
catch up to an active reply by replaying the incoming rows' changes from their
individual read sequences. Overflow leaves the normal stale-page checks in
force. Automatic paging never drops a visible Turn to admit the next page.
When a single Turn is cut off at the newer end, Jump to latest can still
replace the bounded window without bridging the gap.

Cargo uses the published `gpui-base` 1.1.0 from `vendor/gpui_base` with
[patch](../vendor/gpui-base-text.patch). Its text view spaces all blocks alike
and puts the language of a code block beside Copy. `TextViewStyle::with_web_flow`
gives each kind of block its own margins, where the larger of two neighbors
counts, and `with_code_label` gives a code block a header row. `with_stepped_fade`
inks streamed words with the updates that follow them, so it adds no frames to
text that keeps coming. All are off for other callers. `Root::undecorated` leaves out the shadow and border that
`gpui-component` draws around a Linux window, as the app draws its own frame.
An auto-growing field measures candidate widths up to its row limit and
commits the wrap map at the final width. The caret and input method use that
map. Local edits reuse bounded, exact substring widths until the font or
tab stops change or the text is replaced.

Cargo also uses the published `gpui_platform_apple` 0.3.0 from
`vendor/gpui_platform_apple` with [patch](../vendor/gpui-platform-apple.patch).
It clears a frame to its backdrop instead of painting those quads. On an Apple
GPU an opaque backdrop is cleared in an empty pass of its own, so the frame
loads and stores only the tiles it draws in.

A window keeps its last two or three frames in `IOSurface`s of its own and shows
them in a layer above the empty Metal layer, because a Metal layer does not
promise what an old drawable contains. `SceneChanges` compares each scene with
the one before, takes what a live layer recorded and knows in which frame every
tile of 32 pixels changed last. Only tiles that the newest surface does not show as they are now are drawn.
`ScenePart` cuts them out of the scene as a few hundred rectangles at most. Each
starts with the color that the plain panels at the bottom leave there, and what
touches them is clipped to them, all in one pass. So a moving scene costs the GPU
about a third of a whole frame, and about a millisecond more of the CPU at the
speed it has then. A frame of which more than nine tenths changed is drawn whole.
A picture that moves over the whole window is soon compared only now and then,
and a scene that GPUI shows again is not. A frame is shown once its work is
scheduled: in the open transaction while AppKit resizes or activates the window,
and otherwise from the main run loop, which does not wait for it. So a busy main
thread delays a frame that is already drawn. A frame that leaves room for a
native view somewhere else joins the transaction that moves the view. While no
surface is free, a frame is put off to the next refresh and the main thread goes
on. When none comes back for long, the window goes back to drawables. When the
GPU gives up the work of a frame, the window presents its last scene again, which
`Scene::present_again` asks for. The driver state `window_frames` counts both and
the delays. Tests draw random scenes both ways and composite the layers with
Core Animation offscreen, and require the same pixels.

The Apple patch also reuses path scratch
buffers and omits the opaque depth prepass and depth attachment on translucent
windows, where the full-frame surfaces have alpha below 1. The layer keeps
three drawables. With two, the main thread waited up to a display refresh for
one in a tenth of the frames, and lowering the count on a layer in use returned
no memory in our test.

On macOS a translucent window draws over the system's sidebar material, which
the app places below GPUI's view (`appearance/material.rs`). GPUI's own blurred
background takes the tint out of that material. The root view paints nothing,
because an opaque fill there hides the material, and each surface adds the coat
that `appearance::surface` or `appearance::page` names.

The system composites most of the window for each frame it gets, however small
the change, so the number of frames decides much of the GPU time. GPUI's almost
clear window color also matters: with a fully clear one the system makes the
shadow anew for each frame. In a window that is drawn steadily,
as while a reply streams, a new step of the scene or the clock waits up to 100 ms
and shares the next frame.

Stock GPUI asks a window for a frame at every display refresh on Windows and on
X11, also when nothing changes. Cargo therefore uses the published
`gpui_platform_windows` and `gpui_platform_linux` 0.3.0 from `vendor/` with
[one patch](../vendor/gpui-platform-windows.patch)
[each](../vendor/gpui-platform-linux.patch). GPUI already tells the platform when
a window wants a frame, as macOS and Wayland need it, and both crates now wait
for that. The first frame after a pause comes at once and the next ones follow
the display. The source stays awake for three refreshes after the last frame, on
X11 for at least 50 ms, so a steady animation does not stop and start.

On Windows `frame_clock.rs` decides when the vsync thread ticks. While it sleeps
it wakes four times a second, because Windows sends no message about a lost
device or a window on another virtual desktop. A hidden window keeps its request
until it is seen. A touchpad gesture asks for every refresh from the first touch
to the end of its inertia, because Direct Manipulation moves only when it is
updated. On X11 `x11/frame_pace.rs` decides when the refresh timer of a window
fires. At rest it only looks for events four times a second, because the thread of
a graphics driver can read them from the connection without waking the loop. A
hidden window has no timer. The core asks for one more frame when a request came
during a draw, and at every refresh while it keeps the display fast after input.

When upgrading, start from the published crates, replay all four patches, review
the [notices](../THIRD_PARTY_NOTICES.md) and run the scene and region tests.
Drop each patch when upstream GPUI offers the same.

### Libraries for generic interface work

Look for a suitable maintained library before writing generic interface
machinery. Prefer headless APIs or documented theming hooks that preserve the
visual contract, and reuse Radix, cmdk and react-markdown where they already
fit. Popularity alone does not adopt a library, and none is banned. The engine
stays authoritative: a UI library must not introduce a competing durable queue,
provider lifetime or outcome store.

| Need | State | Notes |
| --- | --- | --- |
| Diffs and code presentation | [Pierre Diffs](https://diffs.com/) 1.6.4 adopted (Apache-2.0) | Renders file-change cards, the Changes panel and complete workspace file text. Copy, history data and paging stay in the app. |
| Chat viewport, follow and prepend | Own `SessionView`; assistant-ui rejected | The trial could not preserve the reader's position ([record](archive/assistant-ui-trial.md)). One owner of scroll and anchor behavior. |
| Long lists | [TanStack Virtual](https://tanstack.com/virtual/latest/docs/introduction), candidate | Only where real viewport work needs it. A virtual DOM does not bound stored or read data. |
| File tree | Fixed-height windowing in `FileTree` | Reuses the existing ARIA tree and row layout. Headless Tree, TanStack Virtual and Pierre Trees remain uninstalled. Native WebKit focus, large-folder behavior and performance checks are pending ([findings](reference/runtime-lifetime-and-right-panel-findings.md#file-tree-and-file-viewer)). |
| [Workspace previews](specs/workspace-files.md#local-previews-and-focus-gen-397) | [PDF.js](https://github.com/mozilla/pdf.js) 6.5.438 (Apache-2.0), [Silurus OOXML](https://github.com/yukiyokotani/office-open-xml-viewer) 0.91.2 (MIT), resvg 0.51 (MIT or Apache-2.0), csv 1.4 (MIT or Unlicense) | The active viewer loads only the relevant renderer. Rust bounds reads and rasterizes static vectors. The platform decodes media. Office runs locally with packaged workers and WASM. |
| File viewer | Pierre Diffs 1.6.4 `CodeView` (Apache-2.0) | Virtualized, read-only highlighting for complete text. Large files use bounded plain-text windows. Native WebKit scroll and wrap behavior, performance and bundle impact are pending verification. |
| Resizable panels | [react-resizable-panels](https://react-resizable-panels.vercel.app/), candidate | Only if it removes meaningful maintenance. |
| Streaming Markdown | react-markdown in use; [Streamdown](https://streamdown.ai/docs) if a named gap remains | Preserve Markdown, file links, copy and design semantics. |
| [Visual replies](specs/visual-replies.md) | Pele 1.8.0 (MIT), DOMPurify 3.4.17 (Apache-2.0 or MPL-2.0), KaTeX 0.18.10 (MIT), parse5 8.0.1 (MIT), highlight.js 11.13.0 (BSD-3-Clause) | On-demand, renderer-specific modules. Pele loads one diagram family, DOMPurify filters its SVG, KaTeX emits native MathML, parse5 reads inert fragments. React owns the controls. highlight.js loads the named grammar and maps tokens to the existing syntax palette. The file viewer keeps Shiki. See [evaluation](specs/visual-replies.md#library-evaluation). |
| Component previews and pattern checks | React Cosmos and the UI SDK test helper, development only | See [UI tooling](workflows/ui-tooling.md). Radix remains the runtime. |

Record each evaluation where the decision lands (this table, and
[decisions](decisions.md) when it changes product behavior or adds material
weight): exact version and license; maintenance and React/native-WebKit
compatibility; which custom code disappears and what adapter is added; fit with
canonical engine data, partial history and required states; theming hooks and
bundle impact; one representative native success and one failure or large-input
case; and the decision to adopt, reject or defer, with its reason. Record failed
behavior rather than weakening the comparison to adopt a library.

### Invariants to preserve

Any change to engine or host structure keeps these:

- Durable state and its receipt commit atomically. Commands are idempotent,
  publication follows commit, and sequence/epoch/revision fences hold. A failed
  projection rolls back, and a failed transaction has no effects. An accepted
  command is not completed work.
- Runtime, response permits, shutdown/recovery and workspace ownership stay
  truthful. A missing cache entry proves neither deletion nor a terminal outcome.
- Unfinished content stays readable until relaunch (D-24): no silent eviction,
  persistence or truncation. History and receipts are never silently pruned. Only an explicit
  [archive retention rule](specs/session-archive.md) schedules Session deletion. Normal Markdown, whole-reply copy and supported large-output
  and diff behavior are preserved.
- Provider I/O stays outside decision and SQL work; Tauri and UI types stay out
  of the engine.
- In the native window a child emits events and never holds the window. State
  has one owner and is read, not copied. The
  [window rules](reference/native-rust-ownership.md#inside-the-window) explain
  why.

Each engine command is decided once, by the file that owns its concept. It
returns a `Decision` or a `Refused`: receipt ids, proposed changes, the effect
and what follows the commit. `Engine::decide` routes to it. `dispatch_locked`
keeps the sequence: saved receipt, common refusals, decision, admission,
commit, follow-ups. A new command adds a route and a decision, not another
check there. A caller that acts on a refusal reads `CommandReceipt.refusal`,
never its sentence. Do not combine a feature with a
concurrency rewrite, WAL/readers, an event bus or outbox framework, or unrelated platform and infrastructure work. Structural work
continues when the next feature needs it; unneeded restructuring does not gate M1.

### Queue decision boundary

GEN-60 extracts enqueue, remove, pause, resume and queued-head preparation into
`bytebite-code-queue`; editing a waiting entry (GEN-293) decides there too. It
receives queue/Turn/catalog values and caller-generated IDs and time, returning queue-only changes, a Result receipt outcome and a Kick
intention. It receives neither a Session state object nor the engine/store/provider.
The crate depends only on contracts; its own `no_std` + `alloc` code cannot
import std I/O. Contracts still use std, so this is not a no_std dependency graph.

The engine resolves Session identity, chooses the applicable catalog, hydrates
latest Turn state and revalidates admission after provider I/O. It maps proposals
onto the existing receipt/entity transaction and starts effects only after a
successful commit. Runtime cleanup, version/workspace checks, queue cancellation
and Stop/answer permits remain in the engine, in the same order. Position-limit
refusal also preserves its existing publication path.

The pilot's shape is worth repeating when another concrete command family needs
it. Start with its actual inputs and owned proposals; do not add a shared decision
framework or extract unrelated rules in advance. The [J04 findings](reference/journey-j04-work-control-findings.md#gen-60-queue-decision-comparison)
record the T3 comparison; [verification](journeys.md#gen-60-queue-decision-boundary)
records the checked source and limits.

### Planned structure changes

The architecture plan of 2026-11-14 found the structure problems below. It was
first scheduled after M1, then replaced by decision D-42: rebuild the
foundation, then narrow each boundary as the first step of the feature that
needs it. The foundation is done. The table includes the implemented boundaries
and links to earlier work under [GEN-55](https://linear.app/gencberke/issue/GEN-55).
Track new structure work with the delivery package that needs it.

| Change | Today | Issue | Do it before |
| --- | --- | --- | --- |
| Check import boundaries in lint | Done. `eslint.config.mjs` rejects the UI import boundaries (components reach neither Tauri, contracts, stores, source ports, the real source nor screens; stores and controllers in `app/` reach no components, apart from the composition root `main.tsx`); Rust dependency boundaries are checked separately by `pnpm check:rust-boundaries` | [GEN-56](https://linear.app/gencberke/issue/GEN-56) | Any time; cheapest first |
| Settings and providers own their state | Done. Settings and diagnostics subscribe through their own sources. Appearance, side panels and the settings form are views of one settings store, which reads once at startup and on resync and applies each settings event once. The timeline follows committed display choices. Provider presentation subscribes directly and admission reads the provider source synchronously. Installer progress publishes through the provider source. | [GEN-57](https://linear.app/gencberke/issue/GEN-57) | Provider management, General settings |
| Composer owns draft, send and attachments | Done. The composer flow (`app/composer-flow.ts`) owns drafts, send feedback and attachment intake. Selection and the ordering of first-message receipts remain in the controller until GEN-175. | [GEN-58](https://linear.app/gencberke/issue/GEN-58) | Attachments |
| Provider interface without test providers | Done. `bytebite-code-provider` holds only the interface; the fake provider and the scripted Claude peer live in `bytebite-code-provider-test-support`, the scripted Codex peer is a binary of `bytebite-code-codex`; Codex and Claude use `bytebite-code-runtime` for owned processes | [GEN-59](https://linear.app/gencberke/issue/GEN-59) | Claude Code |
| Queue rules decide from explicit inputs (pilot) | Done. Queue commands and queued-head preparation produce owned proposals in `bytebite-code-queue`; the engine retains admission, commit and execution | [GEN-60](https://linear.app/gencberke/issue/GEN-60) | Steer and queue editing |
| Run one engine test; map changes to checks | Done for the runner: it selects a Cargo suite or one exact test, rejects ambiguous/empty selections and preserves staging/cleanup. Nothing maps a change to its checks automatically; the [testing policy](testing.md#select-checks-by-change-impact) selects them | [GEN-61](https://linear.app/gencberke/issue/GEN-61) | Any time |
| Measure before optimizing | The release baseline and paired streaming measurements are recorded. Use the [measurement guide](testing-native.md#measurement-runs) for the build and workload details. The issue tracks remaining measurement and budget decisions | [GEN-62](https://linear.app/gencberke/issue/GEN-62) | After the first hardening fixes and before performance changes |
| Narrow UI stores and a smaller Session screen | Done in code; the frame-dependent native Session cases and UI parity are pending. One settings store feeds appearance, side panels and settings; the window coordinates selection and draft configuration across Session controllers, each of which owns its history ordering and publishes narrow views (`sidebar`, `frame`, `selectedSession`, `composerView` over `app/view-store.ts`) that the Session screen's sidebar, tab strip, open Session, composer and side panel each subscribe to. `screens/session-screen.tsx` holds the frame's state and composes panes from their own screen modules: the open Session with its timeline and dock, the composer, the launch draft, the sidebar and tabs, the Changes panel, attachment inspection and the Session commands. User-visible copy lives in the wording modules of the components that render it (`*-wording.ts`, `composer-availability.ts`); screens pass the facts. Lint rejects copy, state and effects in `screens/` apart from an allow-list of thirteen screen files with their reasons in `eslint.config.mjs`, and `app/` importing `components/` | [GEN-175](https://linear.app/gencberke/issue/GEN-175) | M2 orchestration work that adds per-Session UI |

The [original proposal](archive/architecture-transition-proposal-2026-11-14.md)
preserves the reasoning, risks and measurement workloads. Turn checkpoints feed
the changed-files line ([GEN-251](https://linear.app/gencberke/issue/GEN-251));
restoring from them belongs to [exact Revert](https://linear.app/gencberke/issue/GEN-42).

[GEN-66](https://linear.app/gencberke/issue/GEN-66) records earlier sizing
against the reviewed M1 source. Acceptance of the installed app is tracked in
[GEN-29](https://linear.app/gencberke/issue/GEN-29). The [M2 packages](https://linear.app/gencberke/document/m2-orchestration-0be2626c13ba)
record the scope of Session coordination, worktrees and window-close lifetime. The [hardening plan](archive/structure-revision.md)
records the agreed scope before packaging. [D-56](decisions.md#d-56-hardening-round-choices-before-the-critique)
sets the conditions for storage experiments and a separate runtime-reuse spec.
The round keeps one ordered writer and excludes a general event bus, a new UI
state library and a repository-trait framework.

## Current durable-history boundary

The paging engine and the shared history interface are assembled in this
checkout. Schema v8 made normalized Turn/Item headers and text parts canonical
and removed duplicate legacy payload tables transactionally. Schema v9 added
stored message attachments. Schema v10 adds Session-owned background tasks,
their lifecycle and bounded output. Schema v11 records the Turn origin and keeps older Turns user-origin. Schema v12 adds the Session archive state; older Sessions read as unarchived. Schemas v13 to v15 add worktree bindings, a child's link to its subagent Item and agent request receipts; v16 adds delegated tasks, indexed by parent and child Session ([session delegation](specs/session-delegation.md#state-the-store-holds)).
Schema v17 stores [fork lineage](specs/durable-history.md#transactions-and-recovery)
in the Session summary and native fork boundaries in Turn headers. A fork can
exist before its first Turn. Older readers must refuse the store.
Sessions, original Requests, command receipts, settings,
Projects and owned-runtime records remain durable. The owning
[paging specification](specs/paged-history.md) describes the accepted baseline
and its verification limits. Selected first-flow evidence is on the
[journey record](journeys.md#a2-first-assembled-native-history-and-message-flow).

Startup reads summaries, Projects/settings and indexed recovery candidates. It
does not hydrate completed bodies or preload all receipts. Current control and
pending Requests are read independently of history; Turn/Item/Request/file pages
and revision-bound UTF-8 text use bounded reads with epoch/sequence fences. The
real host exposes those operations rather than a full selected-Session read.
Full reconstruction remains explicit test/diagnostic functionality, absent from
the ordinary desktop dependency. Large individual output/diff consumers and the
complete paging/native/visual matrix still have open integration obligations.

One engine lock serializes the SQLite writer. Changed canonical entities, indexes,
receipt and sequence are written in one transaction; event projections are
validated before commit. Apply/publication and provider effects follow the
existing ordered boundary. A projection/write failure cannot publish a partial
accepted transition. Live fragments and unfinished content remain volatile; only
authoritative Item completion persists completed bodies. D-37 keeps interrupted
content readable until relaunch. Saved history/receipts are not automatically
pruned. Source structure alone makes no native performance claim.

The UI has one application-lifetime connection plus bounded control/page/text
stores. Navigation/resync fences stale reads; offscreen cache retention does not
determine whether work or a Request is actionable. The current controller still
mirrors other domains; broader feature ownership extraction is later recovery
work, not completed by this assembly.

The host still supplies the application-local store; test overrides exist only
in acceptance builds. rusqlite 0.41.1, bundled SQLite, single-owner inode lock,
WAL journaling and FULL synchronous writes. File-backed stores switch to WAL
after successful migration. External readers keep a snapshot while the engine
commits new work. SQLite normally waits up to 250 ms on contention. Live
history transitions and owned-runtime writes use a two-second busy timeout
while holding the engine lock for contention with another writer.
Migration failure/newer or corrupt stores preserve existing data and expose an
error. These are process-crash guarantees, not a new hardware power-loss claim.
A2 exercised disposable stores; the owner's store/workspaces were not used.

Explicit Quit awaits owned runtimes. Startup recovery interrupts active work and
expires dead-process Requests without replay. Completed history remains readable
without provider availability. Sessions retain provider-native conversation
references for follow-up. After orphan cleanup, eligible interrupted Turns can receive
a fresh continuation, manually or through the opt-in countdown. Earlier Items and
Requests are never replayed. [Session lifecycle](specs/session-lifecycle.md),
[durable history](specs/durable-history.md) and [continuation](specs/session-continuation.md)
retain their surviving guarantees; the paging extension changes the read boundary.

Runtime registry callbacks commit the exact launchd label before registration,
then the validated coalition and boot-session UUID before the private launcher
executes a provider. It receives its environment and prepares the child first.
Once the launcher signals readiness, the host grants execution with one
nonblocking socket write under the engine state lock. Quit or a storage fault
that wins this ordering prevents a new grant. `bytebite-code-runtime` supplies this
boundary to both Codex and Claude for setup probes, inspection and Turn runtimes.
The gated launcher and the older launcher require different executable fields in
their bootstrap messages. A mixed host and launcher pair rejects the message
before starting the child. The shared
`bytebite-code-launcher` preserves the existing recovery-token format.
Cleanup removes a record only after confirmed coalition/job cleanup; failure
keeps it and blocks new work. A provider can give its jobs an exit grace (Claude
does, [GEN-298](https://linear.app/gencberke/issue/GEN-298)): async cleanup then
waits a bounded time for the root to exit after its input closed, sends SIGTERM
to the job and waits again before the kill sweep; a probe's job, which reads
no input, goes straight to SIGTERM. Drop after a cancellation sends such a job
SIGTERM and its wait before the sweep; other jobs are killed at once. An async
cleanup whose caller is cancelled mid-way still finishes before the caller's
task does. A failed async cleanup retries on a blocking
thread even when its caller is canceled before taking the result. Launch
reaping runs outside the engine lock, so history is readable immediately.
Until reaping succeeds, setup and sends are
refused with a reason. The user can retry afterward.
The boot UUID prevents selecting a reused coalition after reboot. Cleanup retains its process scans; scanning on every message or at a fixed 200 ms interval is no longer used. On macOS ownership uses private launchd/coalition APIs with `bytebite-code-launcher` bundled by `pnpm package`; on Windows it uses Job Objects via `bytebite-code-owned-process` with signed release packages built by [release.md](workflows/release.md).

The engine owns a shared Codex process slot per provider instance as well as
the Session's attachment. It waits for a stale or idle process to finish
cleanup before reserving a replacement. The adapter owns a single bounded
process reader and writer and routes frames and control writes by native
thread and attachment generation. Detaching a conversation retires only
its route. The owned job and registry record cover the entire process,
including the time it has no attachments. Claude's attachment owns its
dedicated process. See [runtime lifetime](specs/provider-runtime-lifetime.md).

Before accepting a message, a Turn-bound provider checks its executable version
outside the engine lock, before starting its runtime. The engine then rechecks the
command receipt, current state and setup generation under the lock before
committing. A version marked broken refuses the command before a Turn or message
Item is created, preserving the composer draft. Older releases warn and can still
start work (D-54). Preparation is retained by that bound provider for execution.
A later draft inspection cannot replace its executable. Missing-provider failures
still settle an accepted Turn as specified. A Turn's late version report cannot
overwrite a newer setup generation. Opening history alone performs no version probe.

No folder outside the application data directory is read under the engine
state lock, since a stalled mount would hold every other command (GEN-157).
A command that resolves a chosen folder (draft target, Project, first message,
provider profile) or checks a profile folder reads it first with the lock
released; under the lock it names the same folders again and rereads, at most
three times, if they changed meanwhile, then refuses the command. A repeated
command id, a closing app or a failed store is answered before any folder is read. Checks, sign-in,
titles, usage limits and update probes started by the engine read their folders
inside their jobs, which stay registered so updates and shutdown can stop them,
and apply the answer only while their generation still holds. The store, attachments
and managed workspaces live in the application data directory with the store.

## Project organization and selection

Projects are indexed by app identity with a unique canonical root and stored
manual position. Session summaries carry membership, title, pin and unread.
Migration from v3 creates the Project table atomically; old Sessions remain
folder-only and keep their history, receipts and provider references. No Project
is inferred from a workspace. Promotion and Project removal update all affected
summaries in one transaction. Session deletion removes its Items, Requests, Turns
and associated receipts before removing the Session, then stores the deletion
receipt. An active Turn prevents deletion. The delete command closes a settled
Session’s attachment and waits for confirmed cleanup before committing. Legacy receipts
without a recorded Session association cannot be attributed retroactively.

Selection remains ephemeral but is ordered through an engine command so selecting
and clearing unread shares the same lock/commit order as Request and settlement
updates. The window workspace owns the tab tree and focus. Its controllers serialize
selection before detail reads and discard superseded choices across panes.
One engine connection feeds the visible conversation projections. Each pane
owns its history, Requests, workspace tools and background tasks. The window
owns the New session target, pending sends, drafts by target and reading
anchors by Session. A move keeps the visible projection where possible.
Connection resync only reloads detail and does not reapply selection or
clear a manual mark.
Starting a Session selects it before provider events. Unselected settlement or
new Requests update durable unread. Project grouping, pin ordering and Session
creation ordering map from stored fields; collapse stays in view state. Recent
folders derive from folder-only Sessions.

The draft's optional Project identity resolves its stored root. Missing folders
invalidate the draft instead of retaining a previously valid target. Organization
commands never start provider work or mutate workspace files; explicit target
configuration still performs the existing provider setup.

## What we take from T3 Code

Read at the pinned commit ([README.md](reference/README.md)), mainly `packages/contracts/src/orchestrationV2.ts`, `packages/provider-core/src/server/ProviderAdapter.ts`, `docs/internals/overview.md` and `docs/orchestration-v2/`. These are the ideas that make its session handling work, restated without its implementation:

1. **The app owns identity.** Projects, sessions, turns and items have ids we allocate. A provider's ids are stored as references for resuming and correlating, never as identity.
2. **Sessions are durable, provider runtimes are disposable.** A session survives provider crashes and app restarts, and stays with its provider in the currently planned releases. A provider runtime is opened when a turn needs one and released when idle.
3. **One write path.** Prepare changed entities, commit their saved rows and command receipt in one transaction, then publish and run effects. Provider observations enter that same path. D-27 deliberately omits T3 Code’s stored event log and outbox.
4. **Serialize per session, parallelize across sessions.** Commands and effects for one session run in order. Different sessions run at the same time.
5. **Adapters normalize.** Each adapter turns its provider's protocol into one shared event vocabulary of entity updates. A terminal event from the adapter, not a status field, decides that a turn has ended. An interrupt is a request, acknowledged later by that terminal event.
6. **Capabilities, not names.** The engine asks what a provider instance can do and never checks which driver it is.
7. **A turn records its model selection.** Within a session, model and option changes follow the provider's capabilities; changing provider within the session is deferred for possible future consideration.
8. **A turn settles after required follow-up work.** Checkpoint settlement remains a later policy; D-43's current uncommitted Changes reads Git independently of Turn completion and provider receipts. Historical checkpoint comparisons use captured trees when that capability is connected. Sessions without Git remain usable (D-8).
9. **Restart is a designed path.** After a process loss, effects bound to the dead process (start, steer, interrupt, respond) are not replayed; in-flight turns are closed out and requests that can no longer be answered live are marked so.

## Communication paths

Development sessions coordinate through [handoffs](working-agreement.md#feature-ownership-and-handoffs).
Inside ByteBite, follow the caller and the direction of the request.

| Caller → recipient | Transport and responsibility | Behavior owner |
| --- | --- | --- |
| Desktop → host → engine | Tauri commands carry Rust-defined contracts. The engine validates and commits changes. The UI reconciles snapshots, sequenced events and bounded history reads. | [UI and engine seam](#ui-and-engine-seam), [history contract](specs/paged-history-contract.md) |
| Engine → provider adapter → CLI | The engine selects by capability. Codex uses its app-server, Claude Code uses stream-JSON, Antigravity and OpenCode use the shared Agent Client Protocol (ACP) client. Adapters translate replies into provider events. | [Codex](specs/codex.md), [Claude Code](specs/claude-code.md), [Antigravity](specs/antigravity.md), [OpenCode](specs/opencode.md) |
| Agent in a Session → ByteBite | A local HTTP Model Context Protocol (MCP) endpoint accepts tool calls. The engine checks the calling Session's credential, origin and allowed action. The provider transport above still carries the Turn. | [Endpoint](specs/session-delegation.md#agent-endpoint), [permissions](specs/session-delegation.md#permissions-and-ceilings) |
| Parent → child → parent | A provider can report native child work. ByteBite delegation instead starts a child Session with a task record. Independent Sessions can exchange messages without acquiring that parent-child relationship. | [Native children](specs/provider-subagents.md), [delegated tasks](specs/session-delegation.md#delegated-task-lifecycle), [messages](specs/session-delegation.md#messages-between-sessions) |

For a missing child result, trace the stored task, [delivery](specs/session-delegation.md#result-delivery),
provider observation and parent timeline separately. A visible child row alone
does not prove the parent's agent received the result. Check the exact revision
for retry behavior and distinguish Stop, Quit and process loss.

## Shape

```
UI (React): commands / summary snapshot / detail read / entity updates
                          |
                    Thin Tauri host
                          |
Engine: prepare changes -> SQLite entity rows + receipt -> publish / effect
              ^                                             |
              +--------- normalized provider events <-------+
                              provider adapters -> child processes
```


The Tauri shell is a thin host: it forwards commands to the engine and engine events to the web view. The engine can run and be tested without it. Window lifetime belongs to the host: closing the last window hides it or enters the shutdown path by the saved close preference ([window close and Quit](specs/window-close-and-quit.md), D-11). Explicit Quit follows [durable-history.md](specs/durable-history.md) and awaits runtime cleanup before closing.

## Crates

Start with the fewest that keep the boundaries enforceable. Split further only when a crate holds two things that change for different reasons.

| Crate               | Holds                                                                                          | May depend on            |
| ------------------- | ---------------------------------------------------------------------------------------------- | ------------------------ |
| `bytebite-code-contracts` | Ids, entities, commands, events, snapshots. Serializable. Source for generated TypeScript types. | nothing of ours          |
| `bytebite-code-provider`  | The adapter trait, capabilities and adapter event vocabulary. | contracts |
| `bytebite-code-provider-test-support` | Scripted/fake provider and protocol fixtures for tests and acceptance builds. | contracts, provider |
| `bytebite-code-engine`    | Session state, entity transactions, provider effects, recovery, SQLite and Session-authorized workspace reads; what agents ask through the agent endpoint and delegated tasks; checkpoint settlement is later work. | contracts, queue, provider, checkpoint, runtime (the agent endpoint's connection origin lookup and the resource readout's process reads) |
| `bytebite-code-queue` | Input-only queue command and queued-head proposals; no engine, SQL or provider access. | contracts |
| `bytebite-code-checkpoint` | Git capture: the standalone capture foundation, per-Turn checkpoints and their comparison, branch list, switch and create, checkout inspection, and bounded read-only current-workspace and workspace-tree reads. | contracts, owned-process (Windows) |
| `bytebite-code-runtime` | Owned provider processes (macOS launchd/coalition jobs, Windows Job Objects and Linux subreapers), private transport, cleanup (async callers run it on a blocking thread) and probe exit status; the provider executable search and the executable an adapter selected with it, the bounded setup probe and the bounded JSONL line transport each adapter words in its own messages. | contracts, provider, owned-process (Windows) |
| `bytebite-code-owned-process`         | On Windows, the one constructor for the processes the app starts for its own work: command line, environment block, Job Object, pipes and `NUL`, creation suspended inside the job with only the listed handles, resume, ending the job and a bounded wait. It holds no policy: what may run, when, and with which environment stays with the caller. Empty elsewhere. | nothing of ours                                                                                                                          |
| `bytebite-code-agent-endpoint` | The agent endpoint (GEN-300): the loopback MCP listener, its request checks, the protocol and the definitions of its thirteen tools, with GEN-301's, GEN-69's, GEN-306's `update_progress` and GEN-386's `extensions`. It hands each credential and call to a handler the host connects to the engine, and knows nothing about Sessions. | contracts |
| `bytebite-code-agent-endpoint-conformance` | Development only: the endpoint promises every adapter keeps, run through its scripted provider and a real engine. Adapters name it only as a development dependency. | contracts, provider, engine, agent-endpoint, provider-test-support |
| `bytebite-code-acp` | Agent Client Protocol client: JSON-RPC over an owned agent process, sessions, settings, session updates, permission requests and form elicitations, and what the ACP adapters share above the wire (prompt blocks, streamed replies, tool call items, token counts, task lists, Request bookkeeping). It names no agent. | contracts, provider, runtime |
| adapter crates | `bytebite-code-codex`, `bytebite-code-claude`, `bytebite-code-antigravity` and `bytebite-code-opencode`: provider protocol and policy translation. The Antigravity and OpenCode adapters also use `bytebite-code-acp` (GEN-302). | contracts, provider, runtime |
| `bytebite-code-remote-wire` | Shared ALPN, stream limits, compression and bounded response decoding for native and WebAssembly clients. | none |
| `bytebite-code-remote-io` | Host-owned PTY leases and workspace-relative file transfers with cancellation, bounded memory and verified publication. | contracts, checkpoint, runtime on Unix, owned-process on Windows |
| `bytebite-code-remote` | Separate host and outbound identities joined as one device by a single sign-in, local approval, device membership and lease checks, event cursors and authenticated calls into the engine of each connected computer. | contracts, engine, remote-wire, remote-io |
| `services/remote` | Standalone account directory, web assets, per-account Iroh relay and opt-in push dispatcher. No engine, adapter or Tauri dependency. | contracts |
| `apps/desktop/src-tauri` | The binary: wires adapters into the engine and exposes it to the web view.                | everything above         |

Production dependencies preserve these boundaries: the engine never depends on an adapter crate or Tauri, adapters never depend on the engine, and the engine and the agent endpoint never depend on each other. A driver's headless integration tests may link the engine as a dev dependency; it is absent from the production dependency graph. Adapter protocol details are in each adapter crate's README. The production host registers the built-in Codex, Claude, Antigravity and OpenCode adapters and supplies the
factory for named profiles, which exist for Codex and Claude. The engine owns profile revisions and binds each Session to
its provider instance and native configuration directory. The runtime passes the selected
profile's home to each child and uses the same resolved executable search path for
provider discovery and launch. See [provider registry](specs/provider-registry.md) and
[provider checks](specs/provider-checks.md).

The mechanical check `pnpm check:rust-boundaries` walks declared normal/build
workspace dependency paths, including optional and target-specific declarations;
only dev edges are exempt. It rejects engine/queue-to-adapter/Tauri/desktop and
adapter-to-engine/queue paths. It checks external dependency names at each
workspace edge, without inspecting external package internals. GEN-64 owns the
checker; the [testing policy](testing.md#focused-engine-commands) owns commands
and limits.

### Engine module map

All engine state is one `State` behind one lock in `lib.rs`. Its fields are
grouped as store, shared data, per-Session data, live handles and fences.
A Session's live resources (attachment, steer and answer permits, title job,
restart offer) have one owner, `SessionLive`. Deletion reservations, admissions and
engine-wide jobs and shared runtimes stay in `State`. Sessions sharing a workspace run independently.
Every saved or published change goes through `Engine::transition`,
`Engine::publish` or, for an unsaved projection such as usage limits,
`Engine::publish_projection` in `lib.rs`; a module proposes changes and never writes
SQLite rows or the sequence itself outside the store. Only unit tests import
the parent module wholesale.

Start with the [engine entry point](../crates/bytebite-code-engine/src/lib.rs).
Follow a command through `decide` in `command_decision.rs` to its owner, then
its commit, `after_commit` and the effect or event back to the caller. Check guards before asynchronous work and again when
committing its result. The [queue](../crates/bytebite-code-queue/src/lib.rs)
proposes changes from inputs. Observation, commit and execution stay in the engine.

### Other crate module maps

Use the [workspace manifest](../Cargo.toml) for membership and each crate's
`src/lib.rs` for the current module tree. Start at the boundary that changes.

| Boundary | Source |
| --- | --- |
| Command, event or snapshot | [Rust contracts](../crates/bytebite-code-contracts/src/lib.rs) and [desktop wiring](../apps/desktop/src-tauri/src/main.rs) |
| Provider behavior | [Adapter contract](../crates/bytebite-code-provider/src/lib.rs), [ACP client](../crates/bytebite-code-acp/src/lib.rs) and the concrete adapter |
| Process and workspace access | [Runtime](../crates/bytebite-code-runtime/src/lib.rs), [owned processes](../crates/bytebite-code-owned-process/src/lib.rs), [checkpoint](../crates/bytebite-code-checkpoint/src/lib.rs) |
| Calls from a Session | [Local protocol](../crates/bytebite-code-agent-endpoint/src/lib.rs), [host bridge](../apps/desktop/src-tauri/src/agent_endpoint.rs) and [engine admission](../crates/bytebite-code-engine/src/agent_calls.rs) |

## UI and engine seam

UI and engine boundaries hold whether one session or several build them. Record
the current writer in the [Linear package](workflows/tracking.md#working-an-issue)
and technical path boundaries in its active plan when applicable (D-36).

- **Contracts belong to the engine.** Ids, entities, commands and events are Rust types in the contracts crate. Their TypeScript types are generated (D-3) and never edited in the UI.
- **View types belong to the UI.** Each feature's `<feature>-view.ts` describes what a composite shows, for example a formatted time or a delivery state. View types are not engine state and do not have to match contracts one to one.
- **One mapping per feature.** When a screen is wired to the engine, one module per feature maps contracts to view types. Composites never import contract types or engine stores; screens hold the wiring ([STYLEGUIDE.md](design/STYLEGUIDE.md), "Layers").
- **States must agree.** A state a view type shows, such as an expired Request or a failed send, comes from the glossary or spec. Fixture placeholders remain provisional while the spec settles them. Keep the view aligned in the same change and put residual work where the [issue policy](workflows/tracking.md#where-work-belongs) directs it.
- **Samples are not contracts.** Fixture samples show what the UI can display. They are not evidence of engine behavior.
- **Current workspace reads are independent.** `read_workspace_changes` resolves the folder from Session identity, performs bounded Git I/O outside the engine lock and verifies the binding again. The real feature cache keeps each Session's last list, fences stale selections/epochs and refreshes on open, manual request, a Session switch, window focus and terminal Turn updates. Per-Turn counts come from Turn checkpoints ([changed files per Turn](specs/turn-changes.md)), not from this read. See [workspace Changes](specs/workspace-changes.md).
- **Background task reads are independent.** The background tasks source subscribes to Session task updates and owns the roster, historical header lookups and watched output. Session control carries the checkout and queue wait flags. See [background task reads](specs/provider-runtime-lifetime.md#slice-5-engine-and-host).
- **What the UI needs** from the engine, surface by surface, is listed in [engine-needs.md](design/engine-needs.md). Check a spec or contract against it.

## Simplifications against T3 Code

Each is a proposal the owner can reverse.

- **Desktop bridge.** The local UI reaches its engine through Tauri commands and events. Incoming access and outbound control have different identities. An outbound selection never starts a host.
- **Remote environments.** The desktop client and the web entry in `apps/remote` mount the same Session screen with a scoped data source. A versioned Iroh connection serves a single pinned grant. A device holds one connection per grant, all from one endpoint, because a relay delivers to only one endpoint per key. Each computer keeps its controller and draft scope. On desktop one `SessionWorkspace` owns window chrome and tabs. It resolves a tab to its controller before interpreting a Session ID. Lists, search and archive actions retain that owner even when another computer has focus. The directory authenticates membership. The host checks each operation against local consent, verifies Session state and delegates to the engine or a leased resource. The host advertises optional operations per grant. New write capabilities require explicit host consent. Session changes replay from an exact epoch and sequence while a reader is active. The last view survives a short interruption. Panes share concurrent reads at the same history position within one connection, while each pane commits its own progress. Message files are staged only on the authenticated connection. The host reserves one durable intent including the file manifest, checks the complete bytes, and uses the normal attachment store and admission path. An expired reader, missing range or older protocol falls back to a fresh view. The host owns same-account read progress. A read refers to the activity displayed, so it cannot clear a later reminder. See [Remote access](remote-access.md) for boundaries and recovery.
- **Session hierarchy.** A Session holds Turns and Items. Native children and delegated tasks share presentation but have distinct lifecycles.
- **Entity updates and content fragments.** Metadata/completion updates carry one entity; text and command-output updates carry only appended fragments. No live event carries a whole Session.

## Orchestration across sessions

T3 Code has three separate mechanisms. Switching providers inside a session is deferred; the other two have separate inventory decisions:

1. **Switch with handoff**: changing providers inside a session and handing context to the new provider is deferred. Model and option changes within the same provider are kept when supported.
2. **[Fork](specs/session-fork.md)** lets the user open a new Session from an eligible point on the same provider. Codex, Claude Code and Antigravity support it. Bringing the result back to the source Session remains deferred.
3. **Delegated tasks**: an agent uses an app-provided tool to start a child session with a selected provider and model and receive its result. The tools come from the agent endpoint, one local MCP server for every provider (D-72, [agent endpoint](specs/session-delegation.md#agent-endpoint)).

## Open questions

Checkpoint detection and initial baselines for folders that become Git repositories
remain open. [Session worktrees](specs/session-worktrees.md) shipped in M2. Automatic isolation for delegated children remains separate. Claude protocol decisions are agreed (D-44)
and the Claude adapter runs through the provider boundary in the production
host ([GEN-15](https://linear.app/gencberke/issue/GEN-15)).

## Paged history

The owner selected paged history over a separate full-detail lazy-loading stage
on 2026-11-13. D-34 also accepts detecting cold corruption on first access while
retaining the existing storage-error policy. D-38's correction clarifies simple
upward conversation loading after the broad visual draft was rejected. The
recorded delivery included the schema v8 store, indexed read commands and
a top-edge loader. The owner accepted the result in scope on 2026-11-15
([GEN-11](https://linear.app/gencberke/issue/GEN-11)).

The domain behavior lives in [paged-history.md](specs/paged-history.md), the exact read/event seam
in [the contract](specs/paged-history-contract.md), and engine/UI/integration responsibilities in
[the historical brief](archive/paged-history-brief.md). Summary startup and indexed command-receipt lookup are
included in that package. Turn overviews, nested work/receipt pages and versioned
text chunks prevent a long Session, one large Turn or one output from forcing a
full history load; authoritative live controls remain independent of the viewport.

The active visual proposal is only a small top-edge loading indicator followed
by the preceding Turn, preserving the viewport anchor. The semantic render-index,
manual body-navigation and clipboard-job expansion is withdrawn. Reconcile the
remaining internal read/render proposal with ordinary content presentation; the
[replacement draft](design/paging-states.md) describes the built states.

Preserve the single writer, atomic migration/receipts, completed-content-only
persistence and owned-runtime recovery. Reads need real index bounds and live
sequence fences; clipping a full decoded Session or retaining every visited page
would not satisfy the design. Active provider-work memory and the full list of
Session summaries are measured separately from cold historical content.

The earlier two-stage brainstorm is superseded by this one integrated paging
proposal. No retention/deletion policy, provider context compaction or dependency
replacement has been introduced. Acceptance and read/memory measurements are
specified in the package; the measured results are in the journey record's
foundation completion entry.
