# Delivery recovery

Implementation plan and review record for [GEN-313](https://linear.app/gencberke/issue/GEN-313).
The scope is the December 11 M2 acceptance review's result-loss paths and the
related runtime stall. No release, live account traffic or new UI surface.

- Exercise provider races with scripted peers. An ambiguous push stays
  eligible for marked replay. Preserve normal steering and the original
  prompt's result when a second RPC fails.
- Keep the existing durable queue as the source of retryable input until
  the provider confirms work. Interrupt the gap between commit and send,
  reopen the store, and check the full prompt and child Request notice.
- Separate reading a wait result from acknowledging it. Lose a reply and
  retry without knowing the task ID. Check ownership, size limits and replay.
- Measure the scheduling impact of ingesting provider events under lock,
  preserving per-attachment order, Stop and terminal drain.

## Review record

The original adapters reported Applied on both a silent Codex injection and
a late Antigravity rejection. The corrected scripted suites pass (4 Codex
push cases and 36 Antigravity process cases). The matching Codex input echo
is a fixture exercising positive correlation. Live peers that provide only
an empty RPC response take the uncertain path. No live frequency is inferred.

A blocked send reproduced premature Delivered and a missing Request notice.
The same engine cases now cover failure, user Stop, dropping the engine
without Quit, reopening on the same store, quota resume and notice retry.
Ordinary parent Stop still disposes unstarted results. A refused push and
a completed delivery still settle once. The optional queue field carries
the attempt across restart without rewriting older histories.

Discarding a completed wait reply returned zero tasks on retry before
the fix. A default retry now sees the result without an ID, a mixed invalid
batch acknowledges nothing, and repeating a confirmation is harmless.
The wait, push and lookup checks (17) and endpoint suite (21) passed.
Transport disconnect and discarded engine reply were tested separately.
Existing agents that skip confirmation can see the same result again.
