# Session work controls

Status: draft

[GEN-19](https://linear.app/gencberke/issue/GEN-19) lets a saved Session choose
the next model and options, pause and resume queued work, and steer an active
Turn where its provider supports that action. The assembled app already
supports provider-native permission and Plan modes, queue add/remove and
Resume. Preserve accepted queue entries and the active Turn's captured choices.

[D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements) defers queue
editing and reordering beyond M1. That decision applies to this plan. Agree the
remaining command and view behavior before assigning implementation. In
particular, reconcile the draft's explicit Pause affordance and document how
next choices, errors and an uncertain steer receipt appear on supported screens.

## Implementation order and ownership

1. Specify next-message selection and explicit Pause first. Bind a selection
   change to the saved Session's provider instance and matching catalog. Model
   and options are next-message settings, while already accepted or active work
   uses its own captured setting. Reuse the existing engine `PauseQueue`
   command and durable queue state. Connect actions through the real source and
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
boundary and account for the open shutdown finding
[GEN-90](https://linear.app/gencberke/issue/GEN-90) when selecting queue checks.

## Acceptance and checks

- Change the next model/options, then send while idle and queue while working.
  Previously accepted messages and resumed Sessions retain their captured
  choices. A stale catalog or provider mismatch yields a truthful rejection.
- Pause and resume durable work through normal completion, Stop, restart and
  failure. Verify ordering and races against dispatch and the active Turn.
- Exercise steer only through supported adapters. Check exact Turn identity,
  provider result, duplicate command and Stop/terminal races with scripted peers.
- Select affected queue/admission, provider and app tests, generated contract
  checks when changed, and assembled native flow. Confirm matching approved
  design for visible controls before closing GEN-19.

## Implementation review

Not reviewed. Open findings have not been assessed for any new implementation.
