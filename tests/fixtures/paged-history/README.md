# Paged-history migration fixtures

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
