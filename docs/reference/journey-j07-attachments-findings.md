# J07 — Attachments and editor links research

Status: provisional research; no provider-format or design acceptance is implied. **Read** = source inspection; **observed** = executed observation; **inferred** = conclusion or proposal. No reference app was run. On 2026-11-14 T3 HEAD matched `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, Orca HEAD matched `668089d638c0b72ddf43384696438f61b3b72193`.

## Rows and scope

**Read:** [inventory](t3code-inventory.md) O21, CL11, X21 and [plan](../plans/mock-first-app.md): select/drop/paste, preview, prepare/extract, remove, send and inspect saved attachments; unsupported/unreadable input; file/line links to preferred editor with error. Targets text/code, common images, text-containing PDF and DOCX; scanned-document OCR and spreadsheet/presentation interpretation are deferred. Exact limits and provider mapping remain unverified.

## Breadth — behavior and presentation

**Read:** [Orca composer findings](orca-composer-findings.md) records attachment button, image chips with remove/pending/unavailable, and a pane-wide drop overlay in `NativeChatPaneFileDropSurface.tsx`; paste produces chips or text pills. [Orca timeline findings](orca-timeline-findings.md) identifies file targets; direct read of `src/renderer/src/components/native-chat/tools/lines/NativeChatToolFileTarget.tsx` shows accessible full path and keyboard/click handling that does not expand its enclosing row. It does not establish external editor launch. [Surface designs](../design/surfaces.md) take precedence.

**Inferred mock walk:** select or drop a supported image and document → show preparing then ready previews → remove one → send → inspect the saved attachment in the message → select an assistant file-and-line reference → simulated editor success. A scenario also reaches unsupported/unreadable attachment and editor unavailable, with a reason and retry/remove; never show a failed preparation as sent. A paste action can enter the same intake path. Preserve the draft when navigating away.

## Depth — failure and provider constraints

**Read:** T3 `docs/internals/providers.md` Attachments and stored history: attachments are claimed for a Session outside its workspace; a prompt path does not confer sandbox access. Older image-only readers can fail on persisted file-bearing messages. T3 `packages/contracts/src/chatAttachment.ts` specifies 100 attachments, 10 MiB/image, 80 MiB aggregate images and 50 MiB/file for that pinned T3 implementation; these are reference limits, not Sphyrna or provider guarantees. `apps/server/src/provider/DocumentText.ts` includes DOCX extraction among other formats; inclusion does not establish PDF, OCR, quality or installed dependencies. T3 `docs/user/question-attachments.md` says upload failure retains draft, individual questions retain their files, and input waits for preparation; applicability to Sphyrna provider questions is unverified.

**Read:** T3 `packages/contracts/src/editor.ts` describes different editor launch styles (`direct-path`, `goto`, `line-column`), so one universal CLI argument is not established. T3 `docs/internals/assistant-citations.md` describes quoted assistant-text citations, a different feature from Sphyrna's file/line links; it cannot establish file reference parsing or editor launch. **Inferred:** retain exact path and line where known; if target or editor unavailable show an actionable error rather than claiming open success. File existence, path interpretation, extraction and sandbox behavior need verification before real integration.

**Read, Codex and Claude:** inventory assigns adapter-specific native input formats but does not establish either provider's current supported formats, input limits or safe availability of stored paths. **Inferred:** advertise only verified per-provider formats; retain the original attachment and failed preparation state, and do not send a path as proof the provider can read it. Per-provider supported/unsupported details remain unknown.

## Sphyrna today

**Read:** `apps/desktop/src/components/composer/attachment-chips.tsx` provides a composite and [plan coverage](../plans/mock-first-app.md#journey-board) identifies intake/preview, editor and preference as gaps. Fixtures are neither working storage nor provider support.

## Proposed read model and actions

**Inferred:** draft attachments with ID, display name, kind, size, preparation status/progress/error and preview; message-owned saved attachment references separately; provider capability/limits; file target with workspace context, path and optional line/column; editor selection and launch result. Actions select/drop/paste, remove/retry, send after readiness, inspect saved item, and open target. Partial failures must identify the affected item and retain other draft content.

## Open choices

- **Inferred recommendation:** block sending an unprepared selected item, preserve the draft and allow retry or removal; choose exact provider limits only after versioned evidence.
- **Inferred recommendation:** use preferred editor and report a failed launch with a copyable target. Exact editor catalog and safe path resolution need a draft spec and platform verification.
