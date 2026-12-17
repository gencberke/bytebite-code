# Claude Code adapter

`ClaudeProvider::installed(ExecutableSearch::environment())` discovers the installed CLI; `ClaudeProvider::new(path)` selects a specific executable. Manual is the default mode; `with_mode` also supports Accept edits, Plan and Full access (`bypassPermissions`). Setup checks authenticate and read the catalog without starting a Turn. Each Turn runs in an owned process.

Claude's catalog does not report a default effort. The initial selection presented by the app is `medium` when available, otherwise the first supported effort; this is an app choice, not a provider-reported default. A Turn always sends its selected effort explicitly.

Plan usage limits are read in the same model-free runtime as setup with the
`get_usage` control request (`skip_behaviors`), and a Turn forwards each
streamed `rate_limit_event` as a partial update, before and regardless of its
workspace verification. The [usage limits spec](../../docs/specs/usage-limits.md)
owns the mapping.

Usage history reads Claude Code transcripts under `<config home>/projects`
without starting Claude Code: one record per assistant message usage, keyed by
message and request id, with advisor calls under their own model. The
[usage history spec](../../docs/specs/usage-history.md) owns the mapping.
