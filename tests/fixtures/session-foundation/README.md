# Genuine v1 migration fixtures

Produced on 2026-11-13 from commit `7665f69`, with its production sources unchanged.
Append `capture-v1.rs` to that checkout's `crates/sphyrna-codex/tests/approval_lifecycle.rs`, then run:

```
cargo build -p sphyrna-codex --bins
SPHYRNA_V1_CAPTURE=/tmp/sphyrna-v1-captured cargo test -p sphyrna-codex --test approval_lifecycle capture_foundation_v1_fixtures -- --nocapture
```

The existing Harness opens a real file store and drives the real Codex adapter
against its external scripted peer. Capture runs on a single runtime thread; the
SQLite copy happens synchronously between committed observations, before shutdown.
`completed` includes the first offered approval response, its command receipt and
the completed operation. `pending` is captured with an active Turn and unanswered
Request. Both runtimes are shut down after capture. No live provider calls.

SQL files are Python SQLite `iterdump()` of those captured files with their real
`PRAGMA user_version=1` appended (SQLite dumps omit that header). No rows were
handwritten or edited. `provenance.json` records original file and SQL hashes.
Transient build/log/database evidence is in `artifacts/session-foundation/v1/`.
