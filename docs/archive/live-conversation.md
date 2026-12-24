> Historical assignment retired 2026-12-25 from `docs/plans/live-conversation.md`. Original statuses, links and steps confer no authority or acceptance. See [session-lifecycle](../specs/session-lifecycle.md). Separate scope remains with [GEN-220](https://linear.app/gencberke/issue/GEN-220), [GEN-225](https://linear.app/gencberke/issue/GEN-225), [GEN-35](https://linear.app/gencberke/issue/GEN-35).

# Live conversation

Status: active. [GEN-311](https://linear.app/gencberke/issue/GEN-311),
[GEN-312](https://linear.app/gencberke/issue/GEN-312),
[GEN-232](https://linear.app/gencberke/issue/GEN-232),
[GEN-107](https://linear.app/gencberke/issue/GEN-107),
[GEN-219](https://linear.app/gencberke/issue/GEN-219) and
[GEN-218](https://linear.app/gencberke/issue/GEN-218) hold the core acceptance
criteria. The linked checks below cover related work on the same branch.

The owner requested a local performance and interaction pass on 2026-12-12.
Keep a reader's place, show what the provider actually did, and preserve each
message's destination through Stop, delivery and failure. Keep the existing
visual language. No release, store migration or new permission choices.

## Implementation and acceptance

The Codex lead owns completion on `codex/bytebite-night-1212`, including the
queue decision, ACP input bounds, rendering, native checks and docs. The
composer worker owns follow-up actions and their tests. The tools worker owns
tool input mapping, Claude hosted events and their scripted tests. Keep their
changes at the existing boundaries and serialize builds and tests.

- Queue a message after Stop but before a provider reports completion.
  The Turn can complete, and Resume must still be required. Check the real
  store and process plus the native queue and recovery paths. Exercise both
  shortcut assignments with a missing catalog, engine-owned entries and a
  delayed Stop in the rendered app.
- Keep the running target visible when a later call finishes. Expand input
  only on demand, preserve shell commands, disclose clipping and correlate
  hosted results with their original calls. Check provider process events,
  rendered tool runs, real tool disclosures and the stored result.
- Compare incremental and single-pass Markdown, including split line endings
  and NUL. Measure the same growing code fence before and after, with ordinary
  LF as a control. Reopening a log must use valid metrics after a face change.
  Check selection, Copy, scroll and long content on the assembled app.
- Keep the child list bounded through new launches. Measure mounted progress
  notifications at 20 and 500 children. Check selection outside the list,
  failed reads and live children whose Turns have folded. Correlate a long
  delegation result before paging, keeping unrelated tools visible.
- Preserve the first visible row below an older in-view insertion when
  reading upward. Check both tools and files through a delayed native read,
  then test the reader moving away, the error state and Retry.
- Separate first open from first reopen on a numbered 5 MiB log, at the
  original and a narrower width. Check native geometry and Copy before
  keeping any speedup. Pair the historic capped-output implementations in
  release builds and replace the ineffective timing guard with a regression
  that distinguishes full-tail shifts. Measure published appends to a mounted
  2 MiB output with a 4 KiB control and compare text, selection and Copy.
  Check the real app under shared pressure through trimming and Retry.
- Switch between three live Sessions while a history reply is delayed.
  Keep the error, queue and approval in their own Projects. A late first-send
  receipt must preserve the open history and the accepted choice. Refused navigation
  must preserve the accepted tab, and a missed archive must not erase drafts
  or revive a pending destination ([GEN-187](https://linear.app/gencberke/issue/GEN-187),
  [GEN-311](https://linear.app/gencberke/issue/GEN-311)).
- While Settings covers a reply, keep the text already visible through
  replacement, failure and Retry. Withhold Copy until the full source is
  available. Compare passive return with the same reply already displayed
  and check the first uncovered frame, Copy and stored text separately
  ([GEN-226](https://linear.app/gencberke/issue/GEN-226),
  [GEN-225](https://linear.app/gencberke/issue/GEN-225)).
- Watch limits across a reset between clock ticks. Check read counts, a
  second window, errors and the next authoritative reading. Compare warm
  aggregation on identical synthetic histories without using personal data
  ([GEN-229](https://linear.app/gencberke/issue/GEN-229),
  [GEN-220](https://linear.app/gencberke/issue/GEN-220)).
- Check provider test selection and measure full replacement allocations
  separately from steady appends ([GEN-231](https://linear.app/gencberke/issue/GEN-231)).
  The lead owns these additional paths and their integration.

Use `pnpm check --quick` on the combined tree. Compare affected native states
with the current fixtures, label gaps and keep owner acceptance separate.
Review findings against the same source and repeat checks for affected paths.

## Implementation review

- **State:** no blocking findings
- **Last review:** On 2026-12-12 GPT-6.2 Sol, independent Codex worker
  `flow_review`, checked late selection recovery at `cb33a49c`. The controller
  fixes held. The native check could finish before the next update. On
  `8643cbd7` the same worker verified the strengthened observation in
  `a79fee64` and the whitespace-only change to generated declarations.
- **Earlier reviews:** GPT-6.2 Sol, independent Codex worker `flow_review`,
  2026-12-12, initial combined changes on `dea9f252`, dirty snapshot
  `6ecf48680f719442fa7bddeb2f7a7b2abbbb9d21d0dcf5decb6784fda5c3dc32`.
  It found lost Queue receipt routing, late hosted results and malformed
  payload handling. Follow-up inspection found those addressed and raised
  child list eviction, lookup failures and Claude result framing.
  On `a31e3043` plus `d4c45795c03be478c34a63650c52e1f4ae518dd079dcf15db59c4b552aaa56d3`
  the same worker confirmed those revisions on 2026-12-12. A visual pass
  found that the Stop hint omitted Resume and URL reads counted as files.
  Both have regression coverage. The GEN-107 review found that Retry and
  a downward move before a scroll event could lose the reader's position.
  The cold visit with a running child over 500 rows away led to bounded
  active-first reads in `0d0dff92`.
  At `94ff0a5e`, independent GPT-6.2 Sol workers `tools` and `reading`
  checked output pressure, Stop retries, Claude input, reader movement,
  archive handling and focus. On `dd53e99c`, `reading` confirmed both
  follow-ups for missed archive events and populated list retries.
  These were focused source reviews on 2026-12-12. The requested separate
  Gemini review could not run because its quota was exhausted.
- **Open findings:** none from these reviews. Timing and memory targets
  remain separate measurements
  ([GEN-225](https://linear.app/gencberke/issue/GEN-225),
  [GEN-35](https://linear.app/gencberke/issue/GEN-35)).
