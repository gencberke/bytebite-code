# Paged-history fixtures

## Migration stores

These schema-v6 stores were captured from the running native application using
real IPC, engine, SQLite and the scripted external Codex peer. The product engine
was unchanged from `c78501b`; `9c89044` adds only mock selection behavior and docs.
The capture helper is test-only. [Provenance](provenance.json) records source
artifacts and binary/database/export hashes. They contain disposable test data.

`submitted-v6.sql` contains an active Turn, two unfinished Items with unsaved
content cleared, a pending submitted two-question answer, seven command receipts,
a native conversation reference and the recorded owned runtime. `settled-v6.sql`
contains the completed Turn and expired, delivery-uncertain accepted answer after
outcome-less native resolution. Import each export into a disposable empty SQLite
file; do not modify its version marker to pretend it came from another schema.

The recorded runtime token is historical fixture data. Migration tests inspect
and preserve it; they must not execute it or contact its former process/workspace.
The originating native run verified process cleanup and removed its staged data.
No live provider, real application store or owner workspace was used. These
fixtures establish migration provenance, not paging or owner acceptance.

## Browse store

`browse-v8.sql` is the schema-v8 store the paged-history traversal, restart and
corruption cases open: 41 Sessions, with `session-1` holding a 2122-Item
`turn-4`. The production HistoryStore wrote it after commit and close; it holds
only completed Turns and synthetic workspace and provider data. Each case imports
it into a fresh `history.sqlite3` and reads the long Turn's Item identities from
`paging_items` by `position` before the app starts. [Provenance](provenance.json)
records the captured store's hash, size, row counts and the round-trip check.
