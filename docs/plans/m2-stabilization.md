# M2 stabilization

Status: active. [GEN-310](https://linear.app/gencberke/issue/GEN-310) and
[GEN-70](https://linear.app/gencberke/issue/GEN-70) coordinate the
[pre-M3 roadmap](../roadmap.md#stabilization-before-m3).

1. Preserve the [design references](../design/ui-implementation-checkpoint.md)
   at `fb2f63b9`. Integrate composer, task, panel, archive and balance changes
   with sender navigation and Activity age. Keep Settings provisional.
2. Count starts with scripted peers. Separate receipt replay, fresh messages
   and reset timers. Stop during delivery, restart and explicitly resume.
   Verify that agent input cannot request compaction or lose its sender.
3. Compare covered and ready replies, measure the output close and scan
   synthetic Usage histories. Preserve report totals and literal content.
4. Audit one staged app against the references. Recheck affected actions
   after corrections. Keep visual acceptance, packaging and M3 separate.

## December 13 whole-app follow-up

The independent Product Design and QA pass on `4d0aa3e4` found incorrect
Usage magnitudes, indistinguishable Project roots, request keyboard conflicts,
lost Session state descriptions, Settings navigation gaps and unowned work
after a missing Steer receipt or delegated task. Recheck the fixes in the
assembled app. Measure long-history navigation separately from the large
output return window. Continue to track newly authorized agent chains,
future resets and large-output RSS independently.

## Implementation review

- **State:** no blocking findings in the December 14 provider update review.
- **Last review:** independent Codex QA agent `limits`, December 14, on
  `3aee1027` plus working tree
  `44ec2fbc38fb7e24bd8003aa2742393b0e319faaab4dd7acc92c2b32d4451098`.
  The review found incomplete checks across profiles and a stale target
  while waiting for an installer. Follow-up covered the checks after the
  lock, profile folder validation and cancellation of post-install
  verification on Quit. The reviewer also inspected the earlier scripted
  Stop and delegation evidence. Its own Usage changes were outside this
  independent review.
- **Open findings:** GEN-35 and GEN-225 still need repeatable performance
  evidence. GEN-70 retains the owner decisions below. No release approval.

## Earlier review record

- **State:** no blocking findings in the reviewed changes.
- **Last review:** 2026-12-13, independent Codex agents qa_candidate and
  product_design on `fb2f63b9` plus
  `5d82f2210af0ac8da8338bca512a888846961b43bc45a66ead29c36d444d0294`.
  QA verified the Stop and sender evidence and found agent-initiated manual
  compaction. Design found ambiguous Resume actions, a stale first question
  and a clipped effort label. A QA follow-up on `eebb237d` confirmed
  refusal of new compaction requests and identified older queued commands.
  On the `9b14187e` candidate QA checked the saved queue guard and its
  red-to-green regression. Product Design rechecked all three findings on
  native captures. Neither review grants owner acceptance.
- **Open findings:** GEN-70 for fresh agent work and repeated future resets,
  GEN-225 for dismissal latency and GEN-35 for WebContent retention. No new
  chain cap or release decision is implied.
