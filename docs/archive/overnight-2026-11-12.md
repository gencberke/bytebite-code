> Historical record, archived 2026-11-13. Original location: `docs/overnight-2026-11-12.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Overnight coordination — 2026-11-12

Status: closed at a safe reviewed boundary on 2026-11-12, approximately 06:00
Europe/Istanbul, under the owner's early-stop allowance. Original scope: finish/review R1–R4, then implement
the first durable-history slice after its spec/brief is concrete. Deadline 08:00
Europe/Istanbul. Persist completed messages, not streaming fragments. Actual
provider test Turns use GPT-6 Luna / medium without a numeric cap; avoid waste.

## Roles and communication

- Coordination chat: `01a1cbfa-54fd-7ec0-a943-b6922128f7c1`, host `local`.
  Owns this plan, subsequent specs/briefs, source/evidence review and recommendations.
- Implementation chat: `01a1cc17-a905-77c0-b932-d75b70d17209`, host `local`.
  Retains GPT-6.1 Sol / max; owns implementation, tests and bounded revisions.
- The owner explicitly authorized these two chats to exchange completion,
  blocker and decision messages overnight. This supersedes the prior requirement
  to wait for the owner's completion notice. Report only meaningful changes;
  do not paste transcripts or send routine unchanged progress.
- Keep one implementation writer. Coordination must arrange ownership before
  editing shared status/spec/decision docs while implementation is active.
  This new plan is coordination-owned. No additional chat/agent is required. Use completion/blocker notifications and
  long bounded event waits while idle; do not repeatedly poll unchanged progress.

## Sequence and gates

| Stage | Work | Gate before moving on |
| --- | --- | --- |
| 1 | Finish the four corrections assigned in `first-codex-brief.md`, including real Codex launch/transport compatibility. | Delivery with separate correction diff, tested-source identity and R1–R4 evidence. |
| 2 | Coordination reviews the actual source and evidence; implementation revises any concrete findings. | Explicit reasoned acceptance by coordination. A green suite or implementation self-report alone is insufficient. |
| 3 | Prepare a bounded durable-history spec and implementation brief under roadmap step 5. | Concrete spec/brief matching the accepted scope; unresolved behavior kept out of implementation. |
| 4, conditional | Implement the agreed first durable-history slice, then repeat delivery/review/revision. | Independent review of source, transaction/recovery behavior and native restart/crash evidence. |
| 5 | Record verified outcomes, open defects, limits and the next proposed package for morning. | Reports distinguish delivered, reviewed, accepted and unverified work. Step 5 is not called complete merely because its first subset exists. |

The current corrections take priority over optional progress. If a material
platform, permission or architectural blocker cannot be resolved within existing
authority, preserve evidence and propose options. Continue independent authorized
spec/review work where useful; do not weaken a requirement or repeatedly retry
the same failed approach to fill the night.

## Accepted next scope

One bounded **durable-history** slice: use the already agreed SQLite direction
(D-14), migrations and a single owner of the local store. Preserve the current
Session, Turn, Item and Request history across explicit quit and relaunch. Keep
application identity, visible timeline order and truthful approval receipts.
Persist no credentials. Storage/contract decisions must fit the engine boundary.

Accepted simplification: persist completed messages only; streaming fragments
stay in memory. Completion is a provider Item/message boundary, not necessarily
the end of the whole Turn. User messages are complete on accepted submission.
Active Turn/Request metadata remains durable so recovery is truthful. A crash
can lose unfinished message content; the UI must not suggest that content was saved. A restarted active Turn is visibly interrupted
by application loss; native completion is never invented. Dead live approvals
are unanswerable. Starting work, sending an approval response and other effects
bound to a dead runtime are never replayed automatically. No automatic history
or event pruning in this first slice. The owner also accepted rusqlite with bundled SQLite, one database writer
inside the engine and a store in the application local-data directory. A second
application attempting to own that store receives an explicit error. Corrupt
data is not automatically deleted. Exact durability boundaries and failure
presentation are made concrete in the spec before implementation. The locally
available rusqlite 0.41.1 and its primary documentation were checked; pin and
record the chosen compatible version rather than adding an ORM or database pool.

The first durable-history slice does not include sending the next message, provider resume,
multiple Sessions, project CRUD, Claude, queue/steer, checkpoints/revert or broad
UI polish. These remain separate subsequent packages; the accepted roadmap
order still applies. If the agreed slices finish early, the owner authorized
additional small packages only when their behavior/acceptance is already explicit,
the work is low risk and no new product decision is needed. Scope each package
in writing and retain the same independent review gate. Do not infer authorization
for resume, multi-Session work or any other unresolved behavior from this allowance.
If no suitable package remains, stop assigning work and report that safe boundary. No migration of the current in-memory development run is
promised. Acceptance uses disposable, isolated application stores/workspaces.

The owner selected implementation, not spec-only. If an additional material
choice falls outside this authority while the owner is unavailable, keep that
choice explicit and continue only independent agreed work. Do not invent a new
capability or widen permissions to avoid a blocker.

## Conditional reserve queue

After durable-history acceptance, assess these in order against the remaining time:

1. Close the already recorded U1 hover/keyboard-focus verification debt for a
   bounded set of existing composites, using the native fixture gallery and
   existing design rules. Correct only demonstrated defects with settled behavior;
   leave new interactions, product choices and broad U2 redesign out.
2. Resolve a small, independently reproduced reliability or accessibility defect
   in an already agreed flow if its expected behavior is unambiguous and its
   verification fits before the cutoff.
3. Reconcile stale commands/status/evidence links for the delivered work, if still
   needed. Do not add generic documentation or cosmetic refactors to fill time.

These are candidates, not dispatched assignments. No resume, second-message,
multiple-Session, new-provider or undefined settings package is preauthorized by
this reserve queue. If there is no suitable bounded package, record the safe stop.

## Review discipline and economy

For every delivery, inspect the changed source/patch and confirm its correspondence
to the tested sources. Check agreed invariants, negative/regression cases and
native visible outcomes, actual disk effects and owned-process cleanup where
relevant. Examine failure evidence and remaining gaps; do not accept because a
previous revision passed or because the implementer labels the package complete.

Coordination need not rerun the same suites when source identity, assertions and
artifacts are convincing. Run a targeted independent reproduction only for a new
suspected defect, changed input or unresolved concern. Implementation remains
responsible for combined checks. Prefer existing native suites and narrowly
justified real-boundary regressions; no test-count targets or source-text tests.

Exchange concise status, evidence paths, findings and the next bounded instruction.
Use compact completion/blocker waits rather than repeated full chat reads. No
concurrent native acceptance runs. Use `gpt-6-luna` with `medium` effort for real-provider test Turns, selected
from the live catalog. The owner removed the numeric cap; this is not permission
for redundant retries. Keep the implementation chat on GPT-6.1 Sol / max.
Scripted peers and passive setup probes are separate from model work. Do not run live suites on
every edit or loop paid retries.

## Accepted stop conditions

Deadline: **2026-11-12 08:00 Europe/Istanbul** (05:00 UTC). Do not open a new implementation package in
the final 45 minutes. Near the deadline, finish the bounded operation, save exact
status/evidence and stop assigning work; unfinished cases remain open.

No numeric live-Turn cap, per the owner, when using GPT-6 Luna / medium. Record
actual usage and reasons for retries. Missing model availability/auth/quota or
other failed prerequisites leave explicit gaps; never substitute a different
model or count unrun acceptance as passed.

The owner subsequently authorized a local commit at each meaningful, reviewed
package boundary. Coordination owns staging/commits after the implementation
writer freezes the delivered sources; never commit unfinished concurrent edits.
No push, PR, new provider installation, account/global-config change or
permission broadening. Temporary host sleep prevention for the agreed time is
authorized so the interactive native runner can work; no permanent power setting
change. Computer/app availability is a real execution prerequisite, not a reason
to claim unrun tests passed. No automation/reminder is needed for this one-night
active coordination task.

## Morning report

Give the owner a short list of accepted changes with evidence, unresolved findings
and blockers, actual live-Turn use, any important implementation tradeoff and one
recommended next package. Keep production status honest even if the night ends
mid-package. No automatic next-slice dispatch after the agreed cutoff.

## Current focus and handoff ledger

- **02:48 Istanbul:** owner choices settled: implement durable history after R1–R4
  review; completed-message persistence only; SQLite/rusqlite/bundled/single-writer/
  local-data store; explicit duplicate-owner error and no destructive recovery;
  08:00 cutoff; live tests on GPT-6 Luna / medium with no numeric cap.
- Current implementation turn: R1–R4 only. Its latest report says real Codex passive
  setup/catalog works again and combined verification is underway. This is a
  progress claim, not reviewed acceptance. Do not start the next package yet.
- Current coordination task: receive the correction delivery, verify tested-source
  identity, inspect the actual fix and evidence, and return concrete findings or
  explicit acceptance. Refresh context from this file and the owning spec/brief,
  not from full chat transcripts. Keep each turn on its assigned work.
- Communication: report only delivery, actionable findings, genuine blockers or
  a new bounded assignment. Avoid repeated prompts that dilute the worker's context.
- Temporary sleep prevention is active until 05:00 UTC; PID and creation record
  are in `artifacts/overnight-2026-11-12/sleep-prevention.json`. Release it if the
  authorized work finishes early; never kill a reused/unrelated PID.
- Once a delivery releases shared-doc ownership, record accepted product/storage
  choices in `decisions.md`, update current status and prepare the concrete
  durable-history spec/brief. Do not edit worker-owned shared docs meanwhile.

- **02:55 Istanbul, owner update:** local commits authorized at meaningful reviewed
  package boundaries; additional clear, low-risk packages may follow if time remains.
  Avoid frequent polling and routine messages. Owner reports a macOS app-open /
  developer-verification prompt; coordination is diagnosing the exact launch path
  before claiming unattended native acceptance is reliable.

- **02:59 Istanbul, native-test prerequisite:** the normal automated native/live
  path uses the existing `target/debug/sphyrna-desktop` directly and completed.
  An extra CUA wrapper (`dev.sphyrna.correction`, under the correction artifacts)
  was created only for manual inspection; do not create more per-package app
  identities overnight. Its CUA capture failed with ScreenCaptureKit -3811;
  manual approval/diff repetition is unverified, distinct from passed automated
  native evidence. The owner identified an app-open/developer warning; exact
  prompt text is pending if it reappears. macOS logs also show Documents-folder
  requests from the separate launcher path. Do not assume these are the same
  prompt or alter global Gatekeeper/TCC settings. A blocked native check remains
  explicitly unverified; proceed only with independent work.

- **03:07 Istanbul:** coordination accepted R1–R4 after production-source/test
  inspection, native screenshots and real protocol/disk evidence, with all 276
  delivered source hashes matched. Review note:
  `artifacts/review/first-codex-correction-coordination/review.md`. Implementation
  is finishing its frozen handoff; coordination will then update shared docs,
  make the authorized first source checkpoint and prepare durable-history.

- **03:15 Istanbul, new evidence before commit:** implementation's final handoff
  included a real concurrent Provider::inspect stale-cache reproduction. The
  normal engine interleaving is not reproduced, but aborting an old setup does
  not preempt synchronous runtime cleanup before its unguarded cache write.
  Coordination assigned a narrowly scoped R4 discovery revision to the same chat;
  R1–R3 remain accepted. Hold the initial commit and durable-history dispatch until
  that revision is reviewed. Implementation owns only the assigned Codex source,
  regression and first-codex brief appendix; coordination owns other shared docs.
  Draft durable spec/brief are under `artifacts/overnight-2026-11-12/`, not dispatched.

- **03:25 Istanbul, discovery-revision check:** the regression reproduces both
  stale-newer-success and stale-newer-failure on old source. The generation fix
  is present but verification is currently blocked before the launcher's initial
  transport handshake. Coordination inspected lock scopes and diagnostic logs;
  no cause confirmed. TCC preflight denials are not proof of a displayed prompt.
  CUA explicitly disallows UserNotificationCenter access; respect that boundary
  and do not switch tools to control it. No global permission/quarantine change.
  Implementation is tracing the owned launcher/host wait point, not raising timeouts.

- **03:28 Istanbul, OS prerequisite confirmed:** TCC at 03:19:00 reports an
  existing Documents-folder grant no longer matching the rebuilt launcher's
  code requirement, followed by AUTHREQ_PROMPTING for that helper. The launcher
  sample is blocked in dyld opening its image, before main/socket connection.
  Evidence: `artifacts/overnight-2026-11-12/launcher-documents-permission.log`.
  Safe proposed verification path: stage only generated test executables and
  disposable fixture/control/output data outside protected Documents/Desktop/
  Downloads, preserve their hashes, and collect evidence back through the harness.
  This removes a needless protected-folder dependency; it does not grant access,
  alter TCC/Gatekeeper/quarantine/signing or relocate the user's project.

- **03:34 Istanbul:** relocated discovery regression passes both branches in 1.62s
  with the same compiled test/launcher/peer hashes, disposable files under
  `/private/tmp`, and no permission/signing/quarantine changes. Evidence:
  `artifacts/review/first-codex-discovery-revision/green-staged.json` and log.
  Implementation is carrying the proven staging approach into the required
  headless/native check path; native C1 and final source review are still pending.

- **04:00 Istanbul:** independent coordination review closed R4 and staging.
  All 277 delivered hashes match, full final aggregate/native gates passed, and
  successful/failed staging roots are absent. Review record is
  `artifacts/review/first-codex-discovery-coordination/review.md`. No new live Turn
  for this revision. Source freeze requested; coordination owns checkpoint and
  durable-history publication before dispatch.

- **04:02 Istanbul:** accepted baseline checkpoint `27b69fa` created. D-24/D-25,
  `specs/durable-history.md` and `durable-history-brief.md` are published for the
  same implementation chat. Coordination releases the connected paths/shared docs
  listed in that brief, retains this plan and review, and will not change the
  worker's branch during implementation. H1–H6 are required; no automatic acceptance.

- **04:49 Istanbul, durable-history review:** delivered H1–H6 and all 283 source
  hashes inspected, including native crash/ownership/error screenshots and the
  one Luna/medium H6 trace/file. A separate actual-native probe found H-R1: an
  inProgress work Item in terminal Turn data is marked completed and its partial
  output survives restart. Acceptance/commit held; same chat receives a narrow
  correction with red/green native restart evidence, full check and one H6 rerun
  because terminal normalization changes. Review lives in
  `artifacts/review/durable-history-coordination/review.md`.

- **05:01 Istanbul:** H-R1 correction reviewed and durable history accepted. All
  283 final source hashes match; 26 deterministic native cases and full check pass.
  One H6 normalization repeat also passes on the identical final build; total H6
  usage is two Luna/medium Turns. Coordination owns checkpoint and the next bounded
  reserve brief. No unresolved product decision; full step 5 remains partial.

- **05:05 Istanbul:** durable history checkpointed as `b9901fe`. The first reserve
  package is concrete in `ui-focus-brief.md`: native fixture F1–F6 hover/focus
  verification and only demonstrated fixes under existing rules. Same chat/branch,
  no provider work or new design. Connected UI/harness/docs ownership released to
  implementation; coordinator keeps this plan and independent review.

- **05:14 Istanbul, UI reserve prerequisite:** the installed native WebDriver's
  special-key path dispatches untrusted KeyboardEvent objects without Tab default
  focus movement; repeated Tab did not reach the palette opener. This is a runner
  limit, not a proven component defect. Coordination allowed one bounded existing
  Sphyrna Computer Use/AX attempt without new app identity or OS permission change.
  No UserNotificationCenter control. If unavailable, true keyboard/hover criteria
  remain unverified; synthetic Arrow/Esc observations are labelled component event
  handling only. Do not expand into driver/host work or mark the debt closed.

## Final outcome and morning boundary

- First Codex R1–R4 accepted, with concurrent-discovery correction and generated
  test staging. Baseline checkpoint `27b69fa`; exact review is linked from
  `first-codex-brief.md`. The observed Documents-consent blocker no longer stalls
  isolated test runs; normal protected-folder development permissions remain an
  OS prerequisite and were not broadened.
- Durable-history subset accepted at `b9901fe`, after coordination independently
  reproduced and returned H-R1. Completed messages, truthful recovery, single-owner
  SQLite and atomic command/effect boundaries are verified. Full step 5 is not done.
- UI reserve: the bounded palette focus-return fix and diagnostic runner are
  accepted; physical hover/Tab/context-menu verification is not. All 286 final
  source hashes match. Root check/26 A/C/H regressions pass; 16 fixture component
  variants pass while full-input results remain unverified with exit 1. Review:
  `artifacts/review/ui-focus-coordination/review.md`. Owner visual inspection
  remains open; screenshots are indexed at `artifacts/review/ui-focus/screenshots.html`.
- Actual new native live calls from the agreed overnight start: **6 Turns**, all
  `gpt-6-luna` / `medium`: correction L1–L4, initial H6 and one normalization-fix
  H6 repeat. Source trace ledger: `artifacts/overnight-2026-11-12/live-turn-ledger.json`.
  UI work used no provider/model calls.
- No additional clear, low-risk implementation package is appropriate now. The
  remaining UI criteria need a usable native input surface; the next engine
  package is subsequent messages/native resume and needs a product/spec discussion.
  No new provider, multi-Session flow, settings design, driver patch or permissions
  change is inferred. The owner allowed stopping at this boundary; do not fill
  the remaining time with repeated blocked probes or redundant tests.
- All test apps/owned stages were cleaned. Coordination releases only its verified
  temporary caffeinate process when closing; the release receipt is retained in
  `artifacts/overnight-2026-11-12/`. Codex remains open; no permanent power/security
  settings were changed. Local checkpoints only, no push or PR.

Recommended next conversation: choose the subsequent-message/Codex-resume scope
and provider-history behavior; separately resolve the native input prerequisite
and inspect the saved UI evidence. No implementation is preauthorized by this
recommendation.
