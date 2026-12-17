# Owned provider processes

This crate holds the owned-process runtime shared by the provider adapters,
`bytebite-code-acp` and the engine (`connection_owner`, `process_usage`). It
depends on contracts, the provider registry callback and (on Windows)
`bytebite-code-owned-process`, never on the engine or an adapter. On macOS,
`bytebite-code-launcher` must be staged beside the host/test binary; on Windows,
provider processes run directly inside kill-on-close Job Objects.

`Job::spawn` opens private stdin, stdout and stderr transports for a protocol
process. Stderr is drained to a bounded, in-memory tail and can provide an
excerpt on failure.
`spawn_probe` runs a noninteractive command, retains its exit status, and keeps
its descendants in the same coalition or Job Object. `spawn_version` is the
version convenience entry. Callers bound output and time, then confirm
`cleanup` before publishing completion. Dropping a job attempts cleanup;
failure preserves its durable record.

On macOS the launchd label is stored before registration, then the boot UUID
and isolated kernel identity before the executable is released. Recovery
accepts the existing Codex token format, including records created before the
launcher rename. Cleanup never treats PID reuse or reparenting as permission to
signal another process. Unsupported OSes (non-macOS, non-Windows) explicitly
reject owned runtime launch.
