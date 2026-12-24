> Historical assignment retired 2026-12-25 from `docs/plans/m2-stabilization.md`. Original statuses, links and steps confer no authority or acceptance. See [session-delegation](../specs/session-delegation.md). Separate scope remains with [GEN-70](https://linear.app/gencberke/issue/GEN-70), [GEN-335](https://linear.app/gencberke/issue/GEN-335), [GEN-225](https://linear.app/gencberke/issue/GEN-225), [GEN-35](https://linear.app/gencberke/issue/GEN-35).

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

## December 16 reliability pass

The owner authorized duplicate and false-trigger prevention with no fixed
cap on independent work. An exact repeated reciprocal message without
intervening work is refused during a live chain. A new reset alone cannot
rearm automatic recovery without evidence of progress. Neither guard
detects arbitrary semantic loops. See [delivery](../specs/session-delegation.md)
and [limit recovery](../specs/limit-recovery.md).

## Implementation review

- **State:** no blocking findings for [GEN-344](https://linear.app/gencberke/issue/GEN-344).
- **Last review:** independent Codex QA agent `qa` (GPT-6.3 Astra), December 19,
  on `5d7d47f2` plus `git diff HEAD -- crates/` SHA-256
  `7b303731c40d48d8fb41e60443f07bc3304dc8710ce8a91564f15eed4175f74e`.
  Reviewed shared Codex exit, pending input, sibling Stop and the scripted
  evidence. Only a Turn still waiting for dispatch moves to a new process.
- **Open findings:** none for this fix. Active Turns can still fail on process
  loss. See GEN-344 for platform coverage and [D-80](../decisions.md#d-80-stabilize-m2-before-starting-m3)
  for the performance decision.

## December 16 review

- **State:** the private macOS arm64 install is 0.2.21 (`c8515aa3`).
  It includes the 0.2.20 baseline, GEN-334, GEN-335, GEN-306 and the
  December 16 review fixes (`6bd7a923`). GEN-70 links the checks to each build.
- **Last review:** December 16, independent QA and Product Design on
  `17b209d3` with patch `bcd4e127`. QA found false refusals after Claude
  tools, stale quota warnings cleared by partial reports, and misleading
  retrieval advice for truncated results. Product Design called out false
  save confirmation, ambiguous archive errors, onboarding length, recovery
  timing and unpriced history. Corrections are in the staged native build
  with source fingerprint `d8f42955`. QA verified its earlier fixes on
  patch `4bde65cd` and identified missing ACP tool identity. A live probe
  found that Antigravity 1.5.31 also prompted for the app's own tools.
  With the wrapper recognized, one live Hydrogen Low call in Manual
  completed with one endpoint answer, no Request and an identified MCP
  item. OpenCode's opaque `execute` remains ambiguous. See GEN-70 for
  follow-up evidence.
- **Candidate review:** Gemini 4 Neon High reviewed `a8e53033` in a
  separate checkout. Reproductions showed SQLite write contention during
  Usage, retained permissions after a refused Antigravity connection,
  reuse after an uncertain OpenCode steer, stale installation fallback
  and incomplete sign-in cleanup. Independent QA reviewed the corrections
  on patch `04f58106` and found no further blocker in those paths. Usage
  now discloses skipped reports and breaks chart lines at unknown prices.
  Product Design also verified recovery at zero and archive confirmation
  after external changes in component tests. The suspected missed native
  child launch already counted as progress. New tests distinguish it from
  closing and reopening a child. These checks do not establish behavior
  for upstream events that arrive before the provider identifies a Turn.
- **Live regression:** on `71369e65` a Claude prompt returned
  `authentication_failed` and `no_credential` even though the isolated
  profile passed its passive check. The error now withdraws the account's
  active catalog. Independent QA caught an earlier background task losing
  its process on this path. The regression check now verifies final output,
  retirement and a fresh process for the next message. The original live
  delegation test could seed OpenCode options after the first catalog read.
  With the exact model and effort verified before sending, the release build
  completed one live Codex parent Turn and one OpenCode child Turn with an
  acknowledged result and no extra delivery. Live Claude permissions, FIFO
  and task continuation passed on the same isolated profile. The cause of
  the earlier credential failure remains unknown.
- **Open findings:** memory retention (GEN-35) and Settings dismissal
  latency (GEN-225) remain independent of the history scan measurements.
  Owner acceptance and the decision to start M3 are separate.

## December 14 review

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
