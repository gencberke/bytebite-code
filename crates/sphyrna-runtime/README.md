# Owned provider processes

This crate holds the macOS launchd/coalition ownership mechanism shared by Codex
and Claude. It depends on the provider registry callback, never on the engine or
an adapter. `sphyrna-runtime-launcher` must be staged beside the host/test binary.

`Job::spawn` opens private stdin, stdout and stderr transports for a protocol
process. Stderr is drained to a bounded, in-memory tail and can provide an
excerpt on failure.
`spawn_probe` runs a noninteractive command, retains its exit status, and keeps
its descendants in the same coalition. `spawn_version` is the version convenience
entry. Callers bound output and time, then confirm `cleanup` before publishing
completion. Dropping a job attempts cleanup; failure preserves its durable record.

The launchd label is stored before registration, then the boot UUID and isolated
kernel identity before the executable is released. Recovery accepts the existing
Codex token format, including records created before the launcher rename.
Cleanup never treats PID reuse or reparenting as permission to signal another
process. This remains macOS-only, with the same private APIs as the original
Codex owner; no portability or installed-package verification is claimed.
