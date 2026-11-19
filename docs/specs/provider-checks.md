# Passive provider checks

Status: draft; E3 is a provisional engine and host slice, not an accepted UI
or complete provider-settings journey. D-39 requires automatic checks at
startup and on relevant settings changes, with explanations and retry. Sources:
[D-39](../decisions.md#d-39-m1-mock-coverage-and-owner-refinements), the
[Codex spec](codex.md), [provider registry](provider-registry.md), and the J01
research dossier, which compared T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41` without running it.

## Startup and results

After the host opens the engine, it starts one passive check for every registered
instance whose current adapter declares that setup is required. Other instances
remain explicitly unchecked; no check is invented for an unsupported adapter.
A prior explicit check or valid workspace configuration is not repeated by the
startup trigger. A check has an instance ID, provider name, the adapter's declared
capabilities, whether it is required, checking state, current availability and an
error. A separate, transient last-successful catalog contains its version and
models. Both are scoped to that instance; a fresh application run starts with no
catalog.

If no workspace has been selected, a check uses a fresh disposable directory,
removes it after the provider runtime exits, and leaves the workspace draft empty.
If the host crashes, runtime recovery can reap the process but does not yet track
or remove that disposable check directory.
Selecting a workspace rechecks against that workspace, where provider policy may
differ. A provider check cannot make an invalid workspace valid. Startup waits for
owned-runtime recovery before launching checks. A failed store or failed recovery
is explained instead of silently starting unowned work.
When a successful neutral check runs while the typed workspace is invalid, the
primary provider's version warning and acknowledgement reflect that check, while
the workspace error, availability and model selection stay invalid. A current
check accepts acknowledgement only for its own untested version; when there is no
current availability, an untested version from a preflight can still be acknowledged.

For the Codex passive path, the version probe and app-server use the same chosen
or disposable directory. The probe runs in an owned runtime with a durable recovery
record; cancellation, supersession, timeout and application shutdown reap its
descendants before cleanup is acknowledged. Restart recovery uses the same record
after a host crash. Version output remains bounded and a nonzero exit is failure.

`RecheckProvider` is an instance-scoped retry and invalidation seam. It rejects
unknown instances and adapters without a passive check; duplicate command IDs do
not start another check. Checks for one instance do not change another's results.
The latest check supersedes an older one; a late completion cannot replace newer
state. Cancelled checks remain owned until their cleanup has finished, including
during shutdown. Running Turns keep their bound provider and selection. If a
Turn observes a different provider version while its instance's check is in
flight, that older check cannot present its catalog as current.

The direct and queued Codex admission paths also probe in the selected workspace
using the owned runtime and durable recovery record. A failed first-send probe is
refused; a failed queued probe leaves the head queued and pauses dispatch. After
confirmed cleanup, a completed probe failure for an otherwise valid explicit
follow-up is recorded as a failed Turn with its message preserved; it does not
start or resume provider work. This includes a timed-out probe after cleanup.
Cancellation, failed cleanup or recovery, storage failure and stale setup refuse
the follow-up without a Turn. An untested version still needs the existing per-run,
per-instance acknowledgement before accepting any Turn. An obsolete queued
admission stays owned until cleanup completes, and shutdown waits for it. Timeout
and crash use the same cleanup and recovery boundary as a passive check. When a
fresh preflight or current Turn reports a changed version, the older catalog is no
longer treated as ready and a retry is offered.
Provisionally, a failed refresh, checking state or version invalidation retains
the last-successful catalog for display as stale. A successful, current check
replaces it. The retained catalog never establishes current availability, account
access or model selection, and is never used to admit work. Existing follow-up
preflight rules remain unchanged. Keeping the catalog rather than clearing it
remains an owner choice (PC-08); it is not persisted and makes no claim about
identity across runs.

## Safety boundary and limitations

The Codex adapter's existing passive path checks the executable version, initializes
its app-server, and reads account status, policy and model catalog. It does not send
thread-start, turn-start, login, hook or MCP requests. Scripted process tests verify
the messages sent and cleanup; they do not prove what an installed CLI does
internally. There is no live provider call, installation, sign-in or global config
change in this slice. Claude uses owned `--version` and `auth status --json` probes, then safe-mode
`initialize` with no tools or session persistence. Deterministic adapter checks
are distinct from installed-CLI evidence; live service sign-in is not proven by
a local auth report. The real provider Settings source maps both Codex and
Claude checks, and the host registers the `claude` instance beside `default`.

The current provider registry is immutable during an engine run and E1 defines no
provider-configuration setting. Consequently the host/startup and workspace triggers
are connected, but automatic invalidation from a real provider-settings edit remains
open. The future settings owner must invoke the instance-scoped invalidation after
its durable change, without using a retry to reassign an existing instance ID.

The registry also cannot detect a caller or external environment remapping the same
ID to a different driver or account across restarts. Codex discovery can resolve a
different executable and the account response is not retained as a durable identity.
Do not expose instance reassignment or claim account-safe continuation until an
identity scheme, legacy migration and recovery policy are decided. One alternative
is a separately persisted driver and account identity with migration; another is a
loader that guarantees immutable binding and blocks ambiguous existing Sessions.
Both require owner and implementation review. A retry is a check of the existing
binding, not permission to substitute another instance.

## Provisional default Codex presentation

R5 connects the default Codex check to the shared provider source and Settings
composite. The real connection applies provider-check updates under its existing
snapshot/event sequence and reconnect fences. Settings exposes actual checking,
ready, untested and failed results, retry and acknowledgement; errors retain their
actual explanation rather than guessing missing/sign-in/incompatibility categories.
A result not yet checked is labelled Not checked. This is not complete J01 coverage.

Current availability determines displayed version and testedness. Only when it is
absent may the primary setup's admission warning supply an untested version. The
last-successful catalog is labelled stale and cannot supply a usable selection.
Capabilities come from the adapter; plan support comes from its work-mode catalog.
Instance creation/edit/removal and other unimplemented settings pages are absent
in real mode. Mock still exposes their simulated M1 experience. The existing
launch Check action validates the typed workspace, and saved Session model/options
remain fixed. Provider success/acknowledgement does not validate an invalid workspace.

[Journey evidence](../journeys.md#r5-j01-automatic-provider-state) records the native
flow and independent code/design review. Visual coverage remains partial and
owner acceptance is pending. Real instance identity/CRUD and complete
provider-specific failure classification remain later integration work.
