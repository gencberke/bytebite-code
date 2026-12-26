# Owned provider processes

This crate holds the owned-process runtime shared by the provider adapters,
`bytebite-code-acp` and the engine (`connection_owner`, `process_usage`). It
depends on contracts, the provider registry callback and (on Windows)
`bytebite-code-owned-process`, never on the engine or an adapter. On macOS and
Linux, stage `bytebite-code-launcher` beside the host binary (one level above
Cargo test binaries). Windows runs providers in kill-on-close Job Objects.

`Job::spawn` opens private stdin, stdout and stderr transports for a protocol
process. Stderr is drained to a bounded, in-memory tail and can provide an
excerpt on failure.
`spawn_probe` runs a noninteractive command, retains its exit status, and keeps
its descendants under the same ownership. Callers bound output and time, then confirm
`cleanup` before publishing completion. Dropping a job attempts cleanup;
failure preserves its durable record.

On macOS the launchd label is stored before registration, then the boot UUID
and isolated kernel identity before the executable is released. Recovery
accepts the existing Codex token format, including records created before the
launcher rename. Cleanup never treats PID reuse or reparenting as permission to
signal another process.

On Linux each launcher is a child subreaper in a new session. A private
socket gates exec until the host records the process and authorizes launch.
If the host dies, EOF starts the same kill sweep as Stop. The launcher reaps
direct children until none remain, including descendants orphaned by a
double fork or a change of session. Recovery authenticates with a random
key kept in the registry. It never signals a PID from disk.

The provider starts in a separate process group with a kernel parent-death
signal. Unexpected loss of the launcher kills the provider root unless the
program or a credential transition clears that signal. The signal does not
propagate to grandchildren. Recovery keeps the record if the same root
still runs on the same boot.

Linux needs pidfds and procfs with task children, socket tables and access
to the user's process descriptors. Usage includes resident memory (shared
pages can count more than once) and CPU ticks. The app row counts the host
process only. The launcher bounds the lifetime of cooperating providers.
It cannot contain work handed to an external service or guarantee cleanup
of grandchildren after the launcher itself is killed.
