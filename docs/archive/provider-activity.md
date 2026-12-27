# Provider activity

> Archived 2026-12-27 from `docs/plans/provider-activity.md`. [GEN-369](https://linear.app/gencberke/issue/GEN-369) closed as Done on 2026-12-26. Current behavior and limits live in [provider diagnostics](../specs/provider-diagnostics.md), [usage limits](../specs/usage-limits.md) and [usage history](../specs/usage-history.md) (history can establish a gap only where the preceding reply was scanned; title attempts have no verified token price).

Status: active

[GEN-369](https://linear.app/gencberke/issue/GEN-369) separates observable
work from subscription accounting. Keep automatic child delivery, the
concurrent child limit and recovery decisions unchanged.

1. Classify auxiliary operations in the existing bounded
   [diagnostics](../specs/provider-diagnostics.md) writer. Validate attempted
   and rejected jobs without recording prompt text.
2. Share successful [limit reads](../specs/usage-limits.md) across views in
   the engine. Exercise failure, reset, overlap, expiry and manual refresh.
3. Track child replies in [history](../specs/usage-history.md) after
   deduplication. Compare the provisional Tokens note in both themes with
   scripted provider history, never a live quota experiment.

## Implementation review

- **State:** no blocking findings.
- **Last review:** Independent quotaqa, 2026-12-23, GEN-369 Rust, desktop and
  test diff on `b3eae32d`, SHA-256
  `554c82164181802408df551878a7e53bc835107cb9dfbaa90c81e1c58f0591ec`.
  Follow-up cleared both initial findings on confirmed unsupported accounts
  and resets before read completion. The lead checked the final native
  capture scroll correction and fixture selector in both themes.
- **Open findings:** none. History can establish a gap only where the
  preceding reply was scanned. Title attempts have no verified token price.
