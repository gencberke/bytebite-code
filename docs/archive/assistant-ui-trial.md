# assistant-ui trial

> Historical isolated experiment, 2026-11-14. This record and its retained
> prototype grant no integration, commit, release or further execution authority.
> Product adoption and owner acceptance remain separate decisions.

Status: completed isolated experiment; owner evaluation pending.

## Authority and outcome

The owner requested a narrow assistant-ui experiment on 2026-11-14, preserving
the current design and real Rust/Tauri flow, to identify custom chat code that
can be removed. This chat is the sole implementation/completion owner. Work is
isolated at `/Users/gencberke/.codex/worktrees/assistant-ui-trial/sphyrna-v2`,
based on `b1d8a946acbfa798f3c8825a93fff86141545327`; it does not take ownership
of the concurrent M1/J06 work or authorize integration, commits or model calls.

## Scope and acceptance

- Evaluate assistant-ui beneath the existing composites. The retained narrow
  candidate uses the public `@assistant-ui/store/client` viewport controller;
  engine contracts, IPC, provider execution, message ownership and the existing
  Send/queue/Stop authority stay in place.
- Preserve existing tokens, anatomy, copy and fixtures. Use the existing working
  fixture baseline `0b2c1e7` provisionally; acceptance is still pending.
- Establish which custom auto-follow, jump-to-latest and prepend-anchor code can
  be removed, and record added adapter code and bundle cost as well as deletions.
- Exercise actual native streaming/settlement and Stop, plus the mock-only older
  history loading/retry/anchor flow. Mock paging does not prove real J06 paging.
- Compare same-state before/after native captures in both themes and inspect
  narrow/reduced-motion behavior. Independent visual review is required by the
  repository parity workflow; owner acceptance stays separate.

Composer replacement, Markdown replacement, new product behavior, Rust changes,
cloud services and adoption into the main checkout are outside this trial.

## Selected checks

Use app typecheck/build and targeted lint/format for changed files. The native
parity `main` case protects adjacent real flows; the added focused `chat-scroll`
case covers follow/reading/jump plus native Stop, so a separate `interrupt` rerun
is unnecessary. Use native mock `history` for top-edge prepend/retry/selection.
All native runs use the existing staging runner and run sequentially without
overlapping the main coordinator's native acceptance. Run docs navigation and
whitespace checks at closeout. No automatic full suite or live-provider calls.

## Implementation review

- State: not reviewed.
- Last review: none.
- Open findings: not assessed.

## Evidence and next action

Initial dependency evaluated: `@assistant-ui/react@0.15.36`. Official external
store and thread primitive documentation was retrieved on 2026-11-14:
[external store](https://www.assistant-ui.com/docs/runtimes/custom/external-store),
[thread primitives](https://www.assistant-ui.com/docs/api-reference/primitives/thread).
Installed source is the authority for the exercised API.

The full React runtime bridge passed native `main` and the focused `chat-scroll`
flow, but failed the existing mock `history` prepend-anchor assertion. Moving
Turn order into `ThreadPrimitive.Messages` then left a blank renderer in a
second candidate; that renderer attempt was discarded without claiming a cause
or a passing integration. The retained candidate uses
`@assistant-ui/store@0.3.23`'s public `createThreadViewportAutoScroll` API directly,
so an external message-store mirror and runtime render scheduling are unnecessary.

Historical attempts (all under `artifacts/native/`, all stages cleaned):

| Attempt | Build/run identity | Outcome |
| --- | --- | --- |
| Original UI, native main | `2026-11-14T14-13-17.633Z`, binary `acebbf539e9fe11a704c944e582fbf73963993aca1c721cdb62d0a8cbf27426e` | Passed; before pictures. |
| Original UI, first chat-scroll probe | `2026-11-14T14-18-06.764Z` | Failed because the new probe expected the wrong scripted final text; corrected to the actual `Codex peer finished.`. |
| Original UI, corrected chat-scroll | `2026-11-14T14-18-41.965Z`, same original binary | Passed; before scroll/narrow pictures. |
| Full React runtime, native main | `2026-11-14T14-19-17.512Z`, binary `bf0258b0d567a61f8a41df26f3349864e88149a28599259c03f10dc5b02f8367` | Passed. |
| Full React runtime, native chat-scroll | `2026-11-14T14-19-46.223Z`, same runtime binary | Passed; actual file write, two start commands and one interrupt, preserved draft. |
| Full React runtime, mock history | `2026-11-14T14-20-10.577Z` | Failed prepend anchor; never real paging proof. |
| Runtime-driven Turn order attempt | `2026-11-14T14-22-43.376Z`, retry `2026-11-14T14-25-14.365Z` | Failed blank-renderer/ready prerequisite; discarded. |

The full runtime increased total built JS (including fixtures and mock) from
1,041.86 kB / 358.40 kB gzip to 1,338.07 kB / 444.62 kB gzip, and needed a new
message projection. These measurements describe the discarded full-runtime
candidate, not the final direct-controller cost. The early independent visual
comparison `/root/assistant_ui_visual` found matching anatomy across 12
light/dark pairs, with one listed resize/following difference; final source
requires fresh captures and review.

## Final direct-controller result

The retained experiment delegates bottom-follow intent, resize observation,
scroll-to-bottom and prepend geometry to assistant-ui. Sphyrna keeps the top-edge
load trigger, stable message registration, current markup, composer and all
domain state. `SessionView` falls from 120 to 87 lines; including screen wiring,
the product TypeScript change is a net reduction of 29 lines. The full-runtime
message projection was removed. No Rust, IPC, generated contract, token or
fixture file changed.

An intermediate direct-controller run `2026-11-14T14-30-42.640Z` failed the
reselection follow assertion: registering whole Turns as message elements also
made Turn-bar expansion pause following. Registering actual user/assistant Items
preserved the existing work-disclosure behavior. The final source is recorded in
[source manifest](../../artifacts/assistant-ui-trial/source.json) and a portable
[product/test patch](../../artifacts/assistant-ui-trial/source.patch).

Final binary: `5594467a95e3b0b03b5dcc048237b41f71e27cdbe3326e8ad9561e2101c3d1de`.

| Command | Final evidence | Result and boundary |
| --- | --- | --- |
| `pnpm test:native --ui-parity --case chat-scroll` | [2026-11-14T14-32-01.961Z](../../artifacts/native/2026-11-14T14-32-01.961Z/ui-parity/chat-scroll/result.json) | Passed through real native UI, IPC, engine and production Codex adapter, with only the external peer scripted. Stream follow, reader position, Jump, same-Session continuation, Stop confirmation, retained draft, actual file write and exact two starts/one interrupt. |
| `pnpm test:native --built --mock --case history` | [2026-11-14T14-32-51.634Z](../../artifacts/native/2026-11-14T14-32-51.634Z/mock/history/result.json) | Passed latest-three, loading, reader movement during prepend, failure/retry, reselect/stale-read fences and adjacent mock recovery/queue states. Zero real provider traffic; not real J06 paging. |
| `pnpm test:native --built --ui-parity --case main` | [2026-11-14T14-33-51.109Z](../../artifacts/native/2026-11-14T14-33-51.109Z/ui-parity/results.json) | Passed streaming/settlement, editable working draft, reachable Queue/Stop, Session draft navigation, no follow-up remount and narrow captures. |
| `node --test tests/app/session-runtime.test.mjs tests/app/real-queue-controller.test.mjs tests/app/history-integration.test.mjs` | `/tmp/sphyrna-assistant-ui-app-checks.log` | 30 passed; unchanged controller/source inputs. Complements native evidence. |
| Native build (`tsc -b`, Vite), targeted ESLint/Prettier, `git diff --check` | Native build log and final terminal output | Passed; no full-suite or live-model claim. |

Every final native run records removed staging directories and owned-process
cleanup. The independent main checkout advanced to `0fca238` during this trial;
this checkout remains based on `b1d8a94` and has not been rebased or integrated.

The [entry-bundle measurement](../../artifacts/assistant-ui-trial/bundle-comparison.json)
follows only static imports of the real app entry from Vite manifests, excluding
mock/fixture-only chunks. JS changes from 821,427 to 827,390 bytes (+5,963);
sum of separately gzipped chunks from 281,145 to 283,374 bytes (+2,229).
This is output size, not a CPU, RSS or startup benchmark. The dependency is pinned
at `@assistant-ui/store@0.3.23` and uses its public `./client` export, not `./internal`.

The original and changed trees initially produced the same five documentation
errors because this managed checkout lacked the read-only `harness-bridge`
sibling. A local sibling symlink to the real reference restored resolution;
`pnpm docs:check` then passed with 71 reachable owned documents. No reference
source or checker assertion was changed.

## Final visual comparison and disposition

Independent read-only design reviewer `/root/assistant_ui_visual` opened the
fresh final captures on the exact binary above. Eight main pairs (working,
working-draft, settled-expanded and narrow-settled, light/dark) match the original
UI's anatomy, spacing, type, copy, surfaces, action states and visible focus
outlines. Reading-reduced and following/stopped-full snapshots also match. No
actionable introduced visual regression was found.

One difference is explicitly retained for owner evaluation: after narrowing a
reselected Session, the final controller stays at the end; the old capture stops
short, with the Jump pill over the focused outcome row. The final capture hides
that pill and exposes the existing interruption notice. Compare
[before narrow](../../artifacts/native/2026-11-14T14-18-41.965Z/ui-parity/chat-scroll/narrow-reselected-light-reduced.png)
and [final narrow](../../artifacts/native/2026-11-14T14-32-01.961Z/ui-parity/chat-scroll/narrow-reselected-light-reduced.png).
Dark has the same difference. The old 48 px bottom-follow threshold also becomes
the controller's 1 px default; this is a library behavior difference, not a
product requirement change or an approved exception.

The reviewer opened five mock-history states and loading/retry fixtures in both
themes; cue appearance matches the unchanged fixtures, with no new clipping or
overlap. There is no pre-trial mock-history visual pair. Static images do not
prove motion, prepend position, keyboard focus order or Jump hover/focus.
The passing native history assertions, rather than images, support the mock
prepend result. The fixture baseline remains provisional and unapproved.

Comparable chat-region crops (raw native originals are retained):
[before light](../../artifacts/assistant-ui-trial/before-light.png),
[after light](../../artifacts/assistant-ui-trial/after-light.png),
[before dark](../../artifacts/assistant-ui-trial/before-dark.png),
[after dark](../../artifacts/assistant-ui-trial/after-dark.png).

The narrow controller is a useful candidate for reducing generic scroll
maintenance. This experiment does not establish that adopting the full
assistant-ui runtime would reduce total Sphyrna code: the tested full-runtime
bridge added an external message projection, bundle weight and integration
failures. Composer, Markdown pacing, approvals, durable queue, provider lifetime,
message storage and real J06 paging remain owned by their existing components.

No background implementation or native acceptance remains active for this trial.
No commit, main-checkout integration, live model call or fixture approval occurred.
Source fixes, selected runtime verification, scoped visual comparison and owner
acceptance remain distinct. A later adoption request must reconcile the isolated
patch with the then-current M1/J06 source before integration.
