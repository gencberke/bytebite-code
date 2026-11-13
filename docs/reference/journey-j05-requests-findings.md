# J05 — Approvals and questions research

Status: research for mock breadth and subsequent depth; proposals are provisional. Evidence labels: **read** = inspected source, **observed** = executed observation, **inferred** = proposal/conclusion. No reference app was run. T3 Code HEAD matched pinned `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`; Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193` on 2026-11-14.

The cited T3 `feature-lifecycles.md` declares **target V2 behavior**, not a claim
that every described path is implemented. Its design is read evidence for breadth;
real packages require implementation/provider traces in depth. Where code and
that document differ, the concrete implementation is recorded separately.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O7 and [plan](../plans/mock-first-app.md): approvals and questions, native cancellation, single/multiple choice, free text and optional questions; pending, submitting, resolved, cancelled, expired and uncertain delivery. Preserve partial answers across navigation. Close, deny and Stop have distinct meanings. Question attachments belong to J07; no claim that all providers support them.

## Breadth — behavior and presentation

**Read:** T3 `docs/orchestration-v2/feature-lifecycles.md` Approvals and Ask Questions: an approval is a runtime request tied to an execution node; responding uses its app ID and the native callback, then resolves it. A question is a user-input Request and, when blocking, puts work in waiting; answer resumes it. Unsupported structured questions may be plain assistant text rather than an actionable request. **Read:** `docs/internals/providers.md` Protocol traps: Codex asynchronous questions use a message response and can outlive a Turn and restart. **Inferred mock sequence:** working → approval appears above the composer and timeline shows awaiting input → choose an explicitly offered option → submitting → receipt and resumed work; similarly a multi-step question preserves selections and free text after navigating away, validates required fields, submits and renders a receipt. Include a cancelled or unavailable example accessible in the scenario.

**Read:** [Orca timeline findings](orca-timeline-findings.md) records `NativeChatApprovalCard.tsx`, `NativeChatQuestionCard.tsx`, `NativeChatAwaitingInputRow.tsx`, and `NativeChatResolutionReceipt.tsx`: dock card replaces composer, timeline shows an awaiting row and later receipt; question card offers steps, choice and free text. Orca's recorded states do not establish Sphyrna expiry behavior. [Surface designs](../design/surfaces.md) override reference presentation. **Read:** Sphyrna [surface designs](../design/surfaces.md#conversation-and-requests) keep the composer below a pending Request and give the Request focus; this differs from Orca. **Inferred:** pending/submitting and a stable receipt should share Request identity, while Stop stays reachable during waiting.

## Depth — failure, recovery and provider constraints

**Read:** T3 lifecycle says an approval whose callback is gone fails `not_resumable`; provider request IDs are references, app IDs own Request identity. `docs/internals/providers.md` says Codex async answers commit a resolution and user message together with idempotent command receipt; they may persist past process exit and restart, while blocking questions use a live callback. Provider option IDs must survive normalization. **Read:** [Codex spec](../specs/codex.md) preserves native decision payloads, rejects competing or late responses, does not treat pending approval as consent, and makes Stop cancel/unanswer pending approval without sending a grant. **Inferred:** an acknowledgement loss must render delivery uncertain until reconciled, not retry a different native decision or claim success. Expired/unanswerable is distinct from denial; preserve the receipt and reason.

**Read, Codex:** approval types/choices vary by native schema and version; [provider findings](codex-first-provider-findings.md) document version drift. Async questions are described by T3 but Sphyrna support is not established. **Read, Claude:** structured question, native cancellation and callback recovery remain unverified here. **Inferred:** expose only supported choices per actual Request, preserve opaque native values, and verify restart answerability by response mechanism rather than assuming all Requests survive.

## Sphyrna today

**Read:** `apps/desktop/src/components/session-requests/` contains approval, question, awaiting row and receipt composites and fixtures; `apps/desktop/src/screens/request-mapping.ts` maps approvals. [Plan coverage](../plans/mock-first-app.md#journey-board) identifies connected Codex approvals, with question answers and partial draft preservation missing. Fixtures alone do not establish behavior or visual acceptance.

## Proposed read model and actions

**Inferred:** Request ID, Session/Turn association, kind, target/reason, ordered questions with stable native option IDs, required/multiple flags, capability and lifecycle, plus receipt and error. `answer`, `approve/deny/native-cancel` submit exactly the offered payload; preserve answer drafts in shared controller/interaction state across navigation, clearing them only after a confirmed outcome. A Request independent of loaded history remains discoverable. Stop is a separate work-control command.

## Open choices

- **Inferred recommendation:** retain partial answers in shared controller/interaction state while navigating; restart durability for unsent drafts is not promised by M1. A submitted answer has its own receipt.
- **Inferred recommendation:** distinguish close of a card from a native cancel and denial; do not map a dismiss gesture to permission or assume native cancellation exists. Design the unavailable/uncertain state once provider behavior is known.
