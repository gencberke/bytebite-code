> Historical assignment retired 2026-12-25 from `docs/plans/delivery-recovery.md`. Original statuses, links and steps confer no authority or acceptance. See [session-delegation](../specs/session-delegation.md).

# Delivery recovery

Status: active. Implementation plan and review record for [GEN-313](https://linear.app/gencberke/issue/GEN-313).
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

### December 12 integration review

A native child launch followed by disconnect left an already processed
result queued. Counting all new launches also reproduced the inverse
failure during follow-up settings. Cover settings, Claude's leading wake
and a post-write launch separately, then reopen the durable store. Work
from a leading wake stays visible without confirming unsent input.
An untagged Claude init at write time can still belong to that wake.
Hold its evidence until the prompt is identified. Discard it if the wake
ends first. A scripted disconnect after only the wake's reply previously
left the unanswered prompt marked as verified.

A limited delivery originally displayed a generic continuation. Restoring
the child line exposed a second issue on a fresh attachment. The verified
retry must still allow a later provider continuation. The engine checks
both outcomes. Native `delegation-limit` reopens a limited delivery and
checks one explicit Resume, the original result with a repeat warning
and one child line. The scripted providers cannot establish live frequency.

### Scheduling probe

`eight_streaming_children_do_not_block_the_scheduler_behind_storage`
uses the current-thread Tokio runtime, a parent and eight scripted children
sending 32 fragments each, a concurrent Stop on a blocking worker, and an
external lock holder. The probe releases the holder after the children
emit and a 10 ms timer fires. A 500 ms watchdog breaks the circular wait
in the old implementation. A single debug sample with `measure` enabled
on each revision produced the following figures.

| Observation (ms except count) | Before | After |
| --- | ---: | ---: |
| All sends and timer | 585.15 | 12.28 |
| Lock wait p99 / max | 0.006 / 540.78 | 40.33 / 45.71 |
| Lock hold p99 / max | 1.95 / 505.05 | 1.66 / 20.24 |
| History commit p50 / p99 | 1.54 / 7.76 | 1.19 / 1.61 |
| History commits | 34 | 34 |

The watchdog determined the old stall length. The result demonstrates
scheduler progress under forced contention. It cannot predict normal app
latency. More workers can now wait concurrently, so p99 mutex wait rose.
Each active attachment awaits a single blocking job with up to 32 events
before polling its driver again. This bounds the new handoff only. Existing
adapter channels, idle and setup paths, and SQLite serialization remain.
