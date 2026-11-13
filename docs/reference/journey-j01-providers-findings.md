# J01 — Launch and providers findings

Breadth ready for the M1 mock; depth remains provisional pending the Claude protocol
investigation. Research date: 2026-11-14. **Read** means source inspection, **observed**
means this investigation ran the behavior, and **inferred** means a recommendation or
conclusion from the cited evidence. No provider was run for this dossier.

Sources: Sphyrna at `0b2c1e79371260b101d9bf5bf71d806b987c17e9`;
T3 Code `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`;
Orca `668089d638c0b72ddf43384696438f61b3b72193`. Both reference checkouts
matched their pins. Paths for references are relative to their checkout.

## Rows and scope

- **Read:** P1–P4, P7, P8 and X19 in [inventory](t3code-inventory.md) and J01
  in [the plan](../plans/mock-first-app.md): automatic checks, Codex/Claude
  instances, per-instance model catalog, reasoned unavailable states and retry.
  Installation or sign-in inside Sphyrna is later; the user manages both.
- **Read:** P2 keeps multiple configurations/accounts per driver; P3 wants
  automatically refreshed model lists/options; P4 prohibits checks that open a
  runtime able to start hooks/MCP or login. X19 requires usable GUI-launched
  environment resolution, still to be specified.

## Breadth: states, transitions and presentation

- **Read:** T3 `docs/internals/providers.md` separates driver from instance and
  its own session/catalog state; `docs/user/providers-claude.md` documents
  configuring named instances with separate `CLAUDE_CONFIG_DIR` values.
  `docs/internals/model-manifest.md` says Codex discovers via app server while
  T3's Claude built-in catalog comes from a manifest. That manifest is not proof
  of automatic provider discovery.
- **Inferred:** On app launch and relevant settings changes, each instance moves
  from checking to ready or to missing binary, signed out, incompatible,
  untested-version, or check-failed state; retry initiates another check. A ready
  instance exposes models and their supported options; failed refresh retains a
  clearly stale last-known catalog when available and offers retry, without
  claiming current account access. The selected instance/model is captured on send.
- **Read:** [surfaces](../design/surfaces.md) places launch controls above the
  composer, shows the provider mark in the picker and uses an instance heading
  only when there are multiple instances. Settings is a full page; provider rows
  show command and readiness. Orca's
  `src/renderer/src/components/app-shell/AppWorkspaceShell.tsx` and
  `src/renderer/src/components/settings/` provide layout references as recorded
  in [orca-screens](orca-screens.md); Sphyrna's provider interactions are its own.
- **Inferred:** The mock should make both providers selectable, allow create/edit/
  remove of a named instance and show its checking, readiness and model state
  consistently in Settings and launch. Selection of an unavailable instance
  remains visible with its reason, not silently switched to another account.

## Provider constraints

- **Read:** Codex's first slice uses `codex app-server` and passive initialization,
  account and model reads, as documented in
  [Codex findings](codex-first-provider-findings.md). The installed-version
  observation there is historical, not a fresh check.
- **Read:** T3's Claude integration uses the official TypeScript Agent SDK
  (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`); its catalog
  uses the manifest above. **Inferred:** Claude passive auth and automatic
  catalog discovery remain unknown until the protocol dossier establishes them.
- **Read:** T3 `docs/internals/providers.md` warns that opening a provider
  session may run hooks/MCP or start login; a catalog probe cannot be assumed
  passive simply because no message is sent.

## Sphyrna today

- **Read:** [the plan](../plans/mock-first-app.md) records Codex setup and manual
  checking for one `default` instance; no Claude driver, provider registry or
  capability type. `apps/desktop/src/components/new-session/` contains launch
  and provider-picker fixtures, and `components/settings/` has provider samples;
  the samples do not establish connected instance CRUD or automatic checking.
- **Read:** `provider-instance-picker.tsx` keeps unavailable rows visible and
  disabled with their reason; `launch-connection.tsx` exposes the current
  Codex checking path.

## Proposed source read model and actions

- **Inferred:** Read instance identity, driver, display name, command/config
  summary, status/version, reason, capabilities and catalog with freshness and
  error separately. Read selected instance/model/options and their availability.
  Actions: create/edit/remove instance, retry check, refresh catalog, choose
  instance/model/options, acknowledge an untested version where required, send.
- **Inferred:** Scope checks and cached catalogs to instance identity and fence
  late results after edit/removal, so one account cannot receive another's state.

## Open choices and recommendation

- **Inferred:** Recommend keeping last usable catalog during a failed refresh,
  labelled stale and never treated as proof of readiness; alternative clear it.
  This preserves context while preventing a stale list from claiming access.
- **Inferred:** Recommend a version warning/explicit acknowledgement following the
  existing Codex contract; alternative block untested versions. Exact policy for
  Claude needs evidence and owner review; either is reversible in the policy.
- **Inferred:** Instance editing fields, credential isolation and catalog strategy
  need an owner-facing design/spec. No new permission or auth policy is decided here.

## Depth: failure, recovery and provider semantics

- **Read:** [session continuation](../specs/session-continuation.md) makes a
  Codex untested-version acknowledgement specific to the application run; absent
  authentication, missing workspace and unavailable provider are distinct.
- **Inferred:** Failed checks and failed catalog refresh must not destroy a saved
  Session or invent a usable provider. Exact Claude auth check, version policy,
  model discovery, process environment and instance isolation are open pending
  the separate Claude findings; no live behavior has been verified here.
