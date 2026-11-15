# Provider registry foundation

Status: implemented for the immutable installed Codex and Claude instances.
Dynamic provider-instance management remains outside this foundation. Individual
provider behavior remains governed by the existing provider specifications.

## Purpose and boundary

An engine run receives a registry keyed by non-blank provider-instance ids. The
registry has one primary instance for initial new-Session setup and rejects
duplicate ids. Its entries do not change during the run. Existing single-provider
constructors register the current provider under `default`, preserving the
existing host path. The ordinary host registers `default` as Codex and `claude`
as Claude. `SelectProvider` changes the new-Session draft, preserves its target
and resets model/effort before a fresh check. Setup carries the selected instance
explicitly; late checks cannot overwrite another selection. A new Session
records the selected instance; a follow-up uses
the instance recorded with that Session and never silently substitutes another.
If that instance is absent, history remains readable and the send is refused.

Descriptors expose capabilities implemented by this application adapter, not
everything a provider protocol might offer. The current Codex adapter declares
continuation, interrupt and approvals; steering, questions, rollback, fork and
attachments remain unavailable through it. Capability data is provisional and
does not enable any new commands or change existing admission behavior. An
adapter that does not declare a capability leaves it unavailable; native protocol
claims alone do not make an application operation available.

The Claude adapter declares continuation, interrupt, approvals and questions;
steering, attachments, rollback and fork remain unavailable. The scripted fake
question scenario declares question capability only for its simulated flow. Queued continuation resolves the recorded instance and its own
version acknowledgements; an absent instance pauses the retained queue instead
of using the primary provider.

Version acknowledgements belong to the application run and the exact combination
of instance and version. Acknowledging the same version for one instance does not
authorize another. A late version report from work owned by another instance does
not overwrite the selected instance's setup state. Per-instance check projections
include this run's acknowledged versions, including when a different draft is selected.

## Owned-runtime recovery

Schema v6 adds the owning provider-instance id to each durable owned-runtime
record. Earlier records migrate to `default`, the only instance previously
supported. Migration is transactional with earlier schema steps; a failure
preserves the old store. A live runtime stores and removes its own record under
its instance. An existing runtime id cannot be overwritten or removed by a
different instance.

On startup, each record is handed only to the provider registered for its
stored instance. If the instance is unavailable or reaping fails, retain the
record, expose the recovery failure and refuse new provider work. History remains
readable. A successful reap removes that record before new work is allowed.
Explicit shutdown waits for the startup recovery worker as well as provider
tasks that have left the active-runtime map but have not finished releasing
their resources.

## Integration and unresolved choices

The caller must bind a given instance id to the same provider and account across
restarts. This foundation does not persist or validate a separate driver/account
identity and cannot detect a caller remapping an existing id. Before instance
editing or removal is exposed, specify stable identity, credential/configuration
isolation, how to identify the correct reaper for old records, and what happens to
existing Sessions when configuration changes. Do not treat a renamed or missing
instance as permission to switch providers.

Recommend persisting a separate driver or versioned reaper identity alongside
the instance before dynamic instance management. This could detect a different
driver, although account identity still needs its own definition. An alternative
is to make the registry loader guarantee immutable id-to-driver binding without
another stored field. Moving between these choices requires an explicit migration
and safe treatment of unreaped legacy records. The choice remains provisional;
E2 does not decide the account model.

Headless real-store tests cover migration/backfill and rollback, instance-specific
runtime record ownership and recovery, missing owners, original-instance
continuation and acknowledgement isolation. Scripted provider-process regression
and native/owner acceptance remain separate evidence.
