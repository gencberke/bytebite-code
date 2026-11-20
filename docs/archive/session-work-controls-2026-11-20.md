# Session work controls

> Archived 2026-11-20. Historical record, not a current plan or authority. GEN-19 is built and connected; current behavior is in [session continuation](../specs/session-continuation.md), [queued messages](../specs/queued-messages-draft.md) and [Codex](../specs/codex.md).

Status: draft

[GEN-19](https://linear.app/gencberke/issue/GEN-19) lets a saved Session choose
the next model and options and steer an active Turn where its provider supports
that action. The assembled app already supports provider-native permission and
Plan modes, queue add/remove and Resume. Preserve accepted queue entries and the
active Turn's captured choices.

[D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements) defers queue
editing and reordering beyond M1.
[D-51](../decisions.md#d-51-queued-work-pauses-on-stop-and-recovery) settles
the queue behavior for this plan. Verify ordering and recovery at the engine
boundary using the [queue spec](../specs/queued-messages-draft.md). The desktop
keeps its existing Resume action for held work. Document how next choices,
errors and an uncertain steer receipt appear on supported screens.

## Implementation order and ownership

1. Specify next-message selection first. Bind a selection
   change to the saved Session's provider instance and matching catalog. Model
   and options are next-message settings, while already accepted or active work
   uses its own captured setting. Connect actions through the real source and
   composer mapping with observable acknowledgement and failure.
2. Specify steering per supported adapter using the recorded
   [work-control research](../reference/journey-j04-work-control-findings.md).
   Fence it to the exact active Turn and provider identity. Expose a capability
   only once the corresponding real command path is ready. Keep admitted,
   applied, refused and uncertain outcomes truthful, with no synthetic
   interrupt-and-restart steering or ambiguous delivery replay.

The engine implementer owns queue/control state, admission and generated
contracts. The adapter implementer owns the specific provider control seam.
The UI implementer owns real-source mapping and the composer and work dock
states. Name a single contract writer and completion owner when assigning the
work. Reuse the [GEN-60](https://linear.app/gencberke/issue/GEN-60) decision
boundary. Changes to queue dispatch or shutdown should preserve the store
ownership guarantees covered by [GEN-90](https://linear.app/gencberke/issue/GEN-90).

## Acceptance and checks

- Change the next model/options, then send while idle and queue while working.
  Previously accepted messages and resumed Sessions retain their captured
  choices. A stale catalog or provider mismatch yields a truthful rejection.
- Verify engine behavior for FIFO advancement after normal completion and for
  hold and Resume after Stop, restart or failure. Check dispatch races with the
  active Turn and preservation of accepted choices.
- Exercise steer only through supported adapters. Check exact Turn identity,
  provider result, duplicate command and Stop/terminal races with scripted peers.
- Select affected queue/admission, provider and app tests, generated contract
  checks when changed, and assembled native flow. Confirm matching approved
  design for visible controls before closing GEN-19.

## Implementation review

Engine self-review, 2026-11-20, GPT-6 / Codex, chat `01a1f7ce-328c-7112-be5d-ed3bf59547c0`. Reviewed the catalog and Turn fences, interrupted-work admission, recorded steering outcomes and queued input ownership in GEN-115, GEN-120, GEN-121 and GEN-125. A queued message carrying files now stays intact when a text-only steer is requested. No blocking engine findings remain in that scope. The assembled native controls still require implementation review and acceptance.
