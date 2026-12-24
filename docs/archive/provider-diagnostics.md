> Historical assignment retired 2026-12-25 from `docs/plans/provider-diagnostics.md`. Original statuses, links and steps confer no authority or acceptance. See [provider-diagnostics](../specs/provider-diagnostics.md).

# Provider communication diagnostics

Status: active

The December 19 M3 Night Shift covers
[GEN-81](https://linear.app/gencberke/issue/GEN-81). The issue lead owns the
assembled result against the [provider diagnostics spec](../specs/provider-diagnostics.md).
No live calls, export, raw transcript, replay or changes to the app error viewer.

1. Define closed diagnostic categories in `bytebite-code-provider`. Observe
   the existing Codex, Claude and shared ACP transports in their own crates.
   In `bytebite-code-runtime`, classify one decoded frame before routing.
   Preserve prompt guards, write cancellation and shared connection ordering.
2. In `bytebite-code-engine`, expose a bounded writer through the runtime
   registry. Verify private data exclusion, queue loss, directory and file
   redirection, age and size limits. Exercise the existing Codex and Claude
   scripted `crash_diagnostics` suite against the actual on-disk records.
3. The desktop integration owner connects the fixed directory action and
   bounded shutdown flush. Verify the Diagnostics row against its pending
   fixture, including unavailable storage and recovery. Check scripted ACP
   traffic, concurrent Sessions and the absence of duplicate sends with
   independent QA before owner review.

## Implementation review

- **State:** no blocking findings
- **Last review:** December 19, 2026. Independent Codex QA (GPT-6.3 Astra, reliability) reviewed the backend on `6ce53f24`, the integrated tree `9658d818` on `ca60da10` and its follow-up `0c9ff368`. The follow-up confirms terminal and direction classification, progress filtering, torn-write isolation, retry handling and shutdown order. The test for focus retention uses the embedded driver's click on a focused button. See the [December 21 follow-up](m3-review.md#implementation-review).
- **Open findings:** none. The review did not exercise Windows, physical keyboard activation or sustained queue saturation.
