> Historical assignment retired 2026-12-25 from `docs/plans/external-sessions.md`. Original statuses, links and steps confer no authority or acceptance. See [external-sessions](../specs/external-sessions.md). Separate scope remains with [GEN-345](https://linear.app/gencberke/issue/GEN-345).

# External Sessions

Status: active

The [GEN-79](https://linear.app/gencberke/issue/GEN-79) lead owns integration
against the [external history spec](../specs/external-sessions.md). The M3
Night Shift covers local implementation with disposable profiles and scripted
providers. Real histories and live account checks are excluded.

1. Providers decode bounded native transcripts. The engine discovers recent
   files under a pinned profile, verifies the Project and filters duplicates.
   Check changed roots, unsupported records, limits and absence of writes
   with temporary histories and a real store.
2. Compare the selection and confirmation [proposal](../design/ui-implementation-checkpoint.md)
   with the [owner decision](https://linear.app/gencberke/issue/GEN-346)
   before enabling host access. Map the approved states to generated contracts.
   Keep paths inside the engine. Invalidate stale selections.
3. Revalidate the source and commit settled messages, binding, reference and
   receipt atomically. Exercise a lost reply, duplicate and archived Sessions,
   refusal and restart. On failure leave the source and existing store intact.
4. Prove the original conversation is safe to resume before sending. Exercise
   unavailable, changed and concurrent histories and exactly one explicit
   follow-up per provider with scripted peers. Compare the assembled app to
   approved states and confirm startup and search do no discovery.

## Implementation review

- **State:** review required
- **Last review:** December 19, 2026. GPT-6.3 Astra QA reviewed the read-only preview on `fc81866c` and the fixes on `90c1a995`. The saved profile check, turn-context match and oversized history skip each have a regression test. Independent product review covered synthetic selection and confirmation. The proposal clarifies retained counts and improves checkbox contrast. See the [December 21 follow-up](m3-review.md#implementation-review).
- **December 22:** The owner selected an action below the composer and same-ID continuation with read-only fallback. Independent QA identified source replacement, early promotion to a confirmed reference, queue admission and missing exact-path verification. The fixes need integrated review. Claude stays read-only pending pre-prompt identity support. No live profiles are needed for the scripted path.
- **Open findings:** none blocking for the reader. GEN-346 covers the product decision. Admission and continuation require their own review, including Claude's ability to establish the original identity before sending.
