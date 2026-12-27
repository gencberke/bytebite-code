# Extensions

Status: draft

[GEN-386](https://linear.app/gencberke/issue/GEN-386) covers management and
the handoff to the [slash menu](slash-menu.md). The owner chose an Extensions
page from the sidebar below Dashboard, assignments by Project and harness,
update visibility and native configuration that can also affect the CLI
(2026-12-26). The owner chose the standalone layout in `ce1ab270` with grouped
types, clearer filters and larger stacked harness marks. See the
[visual reference](../design/ui-implementation-checkpoint.md#extensions).
The [gallery](../../apps/desktop/src/components/extensions/extensions.fixture.tsx)
uses fixed examples. Fixture controls never change native settings.

## Purpose

See what a Session can use, change access for a specific Project and provider
profile, and review what an update will affect. Settings can hold preferences.
Extensions is a destination like Dashboard. The Session tab strip stays
out of this page. Its sidebar entry remains available from a conversation.

## Connected scope

The desktop reads local declarations on entry and refresh. An icon identifies a
reader of that file. A dimmed group means the file does not establish whether
the harness enabled the resource. A slash search that missed in the harness
but matched locally explains the difference. Installed includes configured
entries and local Skill folders, even when a harness has not loaded them.

| Source       | Desktop behavior                                                                                                                                                                                                                                                                                                             |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Codex        | Read profile and Project config, profile Skills and shared `.agents/skills`. Toggle an existing plugin or MCP declaration. Add or remove an HTTPS server.                                                                                                                                                                    |
| Codex plugin | Set or remove one Project's activation preference for a plugin declared in a profile. All Codex profiles share the Project file. Enabling there is unavailable when multiple profiles could resolve it differently.                                                                                                          |
| Codex Skill  | Save or remove a path rule for the exact file in the chosen profile. A Skill inside a Project has its own path. A global file has the same rule across Projects.                                                                                                                                                             |
| Claude Code  | Toggle existing user, shared and local plugin declarations. Set and reset a profile plugin in one Project's `.claude/settings.local.json`. Read user servers from `.claude.json` and add or remove them with `claude mcp`. Add or remove HTTPS servers in Project `.mcp.json`. Block a server or remove the local rejection. |
| Antigravity  | Read the shared and personal Skill folders. Add, remove and toggle profile and Project MCP declarations. Toggle explicit plugin flags in the profile.                                                                                                                                                                        |
| OpenCode     | Read profile and Project plugins, MCP servers and local Skill folders. Add, remove and toggle servers in JSON or JSONC. Preserve the recognized V1 or V2 layout. When both config files exist, show both read-only.                                                                                                          |

[Claude's approval rules](https://code.claude.com/docs/en/settings-reference#disabledmcpjsonservers)
apply when adding or unblocking a Project server. Claude can connect immediately
if a prior rule grants access. A Project-file rejection is distinct from the
`/mcp` switch in Claude. Multiple profiles may read the same Project files.
[Antigravity](https://antigravity.google/docs/mcp/?tab=cli) reads
`.agents/mcp_config.json` and `~/.gemini/config/mcp_config.json`.
[OpenCode](https://opencode.ai/docs/migrate-v1/#mcp-servers) uses
`mcp.servers` in new files. The editor preserves unrelated JSON bytes and
rejects duplicate keys, malformed entries and ambiguous server layouts.

The [Codex config reference](https://developers.openai.com/codex/config-reference)
defines activation and exact-file rules. Native edits use a pinned folder,
a fresh revision and private staging under the app data folder on the same
volume. macOS and Linux publish owner-only files. Windows refuses active
writers, junctions and multiply linked targets. Replacing an existing file
preserves its access rules. If Windows displaces a concurrent change, review
the recovery copy named by the error before retrying.
No harness is restarted. Already running Sessions may keep their current access.

### MCP servers across harnesses

Installed shows one row per server address, whichever files declare it. Its
details switch each profile and list the Projects that add it themselves.
Adding a server writes it, turned on, to every chosen harness under a unique
native ID. Each harness reports its own result and retry.

- The address stays in the engine. The window gets an opaque identity, and
  the engine copies an address to another harness itself. An entry with
  headers or other settings is never copied.
- Claude Code rewrites `.claude.json` while it runs, so only its own command
  changes that file. It has no off setting there: turning a server off
  removes the entry, and the last entry asks first.
- Sign-in runs the harness's own command and opens the browser. The harness
  keeps the credentials. It is offered for profile entries only, because a
  Project's configuration would run in that Project. Leaving the page or
  cancelling stops the command, and so does Quit. No sign-in state is read, so the page never
  claims that an account is connected before the user signs in there.
- Claude Code refuses to sign in without a terminal. macOS and Linux provide
  one through `script`. On Windows, and for Antigravity, the page says to
  sign in from the harness.

Discover has a local list of operator-documented MCP endpoints for
[Figma](https://developers.figma.com/docs/figma-mcp-server/remote-server-installation/),
[Linear](https://linear.app/docs/mcp), [Vercel](https://vercel.com/docs/agent-resources/vercel-mcp),
[Notion](https://developers.notion.com/guides/mcp/get-started-with-mcp),
[Cloudflare](https://developers.cloudflare.com/agents/model-context-protocol/cloudflare/servers-for-cloudflare/),
[OpenAI Docs](https://developers.openai.com/learn/docs-mcp), Sentry,
ElevenLabs and HyperFrames.
Updates compares [local marketplace](https://developers.openai.com/plugins/build/plugins)
entries under `plugins/` with matching Codex cache manifests for each
profile. This comparison is local and only checks semantic versions.

### Skills across harnesses

Installed shows one row per Skill folder outside a Project. Its details
switch each harness. The app never moves, copies or deletes that folder.

| Harness     | On                                  | Off                                          |
| ----------- | ----------------------------------- | -------------------------------------------- |
| Codex       | Link in its `skills` folder         | Remove the link, or `skills.config`          |
| Claude Code | Link in `~/.claude/skills`          | `skillOverrides` in the profile's settings   |
| OpenCode    | Link in `~/.config/opencode/skills` | Remove the link, or a `skill` permission     |
| Antigravity | Link in `~/.gemini/config/skills`   | Remove the link. It has no other off setting |

- OpenCode also reads Claude's folder. Turning a Skill on in Claude Code first
  turns it off in OpenCode if it was not on there. Turning it off again removes
  that setting unless another Skill has the same name.
- Codex, OpenCode and Antigravity all
  read `~/.agents/skills`. A link that another harness still uses stays, and
  the harness's own setting hides the Skill instead.
- Claude Code and OpenCode settings name the Skill, so one covers every Skill
  of that name. Codex names the file.
- The only link to a Skill is never removed, since the app could then no longer
  show it. The harness's setting hides it, and Antigravity's switch explains
  that it has none.
- A setting the user made by hand, such as `name-only` or `ask`, is left for
  the harness.
- Windows uses a folder junction, which needs no special permission.
- Codex 0.180.0 and OpenCode 2.6.7 listed a linked Skill on 2026-12-27. Claude Code
  documents links. Antigravity needs a sign-in to list Skills, so its reading
  of a link is unverified.

### Public sources and the Skill library

**Add** takes a server's name or link, a GitHub repository or a folder.
Typing stays local. A request leaves only when the user presses a search
button, and it carries only the typed name or repository.

- **MCP Registry:** each result shows the domain or GitHub account the
  registry checked, and that ByteBite did not review it. Only HTTPS servers
  that need no key are offered. The rest are counted.
- **GitHub:** lists the Skills of a public repository at one commit. If it has
  a `skills` folder, only those are listed. A Skill with links, more than 200
  files or more than 10 MB is refused.
- An added Skill goes to `skills` in the app data folder, turned off
  everywhere. The app never runs its files. A chosen folder stays in place
  and the library links to it.
- **Remove from library** deletes a downloaded copy only when no harness links
  to it, including one removed from the app. An incomplete check removes nothing. For a chosen folder it removes only the library's link.
- The library has no update check. Remove a Skill and add it again.

### Agent proposals

A main Session's agent can call `extensions` to list MCP servers or propose
adding, switching or removing one. The list has names, harnesses and states,
without addresses or another Project's entries.

- A proposal changes nothing. A card in that Session waits for the user in
  every work mode, Full access included, because the server also loads in
  later Sessions. The call returns at once and the answer is not sent back.
- An addition preselects only the asking harness. The user picks the harnesses
  and the Project. Changes cover profile entries only.
- One proposal waits per Session and a newer one replaces it. It is kept in
  memory, so Quit drops it. A declined change is refused for the rest of
  that Turn.
- The engine accepts the same HTTPS addresses as the Add dialog, in plain ASCII
  so that a look-alike letter cannot pass for a known host. A server that
  needs a key or a command stays with the user.
- Side chats and delegated children cannot propose. The phone does not show
  the card.
- Installed names the agent and Session behind an approved addition. Settings
  keep that note by the server's native ID, without its address.
- **Ask an agent** in Discover, Installed, the Add dialog and a server's
  details prepares a new Session's draft. It keeps text already there and
  never sends it.

### Plugin marketplaces

Opening Extensions, typing a search and checking local versions start no CLI
and make no network requests. Selecting a profile in Plugin marketplaces
requests that harness's catalog. The CLI may use its own network and account.
Plugin actions use that profile's CLI outside any saved Project. They can
affect the terminal and other clients. No CLI confirmation bypass, supplied
shell arguments or automatic retry is allowed.

| Profile                                                         | Browse and change                                                                                                                       |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| [Claude Code](https://code.claude.com/docs/en/plugins/install)  | Search available entries and installed user plugins from the CLI. Install or check and update one plugin in user scope.                 |
| [Codex](https://developers.openai.com/codex/plugins/)           | Search the configured catalog. Install a plugin or ask Codex to reinstall an enabled plugin from its current source.                    |
| [Antigravity](https://antigravity.google/docs/plugins/?tab=cli) | Browse installed plugins and the selected official and partner examples. Enable, disable or install by an exact official or partner ID. |
| [OpenCode](https://opencode.ai/docs/plugins/)                   | Read configured profile packages. Add an exact npm package version or ask the CLI to update one configured package.                     |

Closing a catalog stops the listing command. Confirmed changes run to
completion or their own timeout. OpenCode listing reads the requested
profile configuration only. A truncated Skill or marketplace scan does
not block writes when all configuration sources are known. The engine
validates the profile binding and refreshes the selected listing before a
catalog action. Manual package entry is restricted to exact npm versions
and the two Antigravity registries. A listing does not verify executable code
or pin the bytes the provider will download. Native commands may activate
the result immediately. A check and update is a single confirmed CLI operation.
Failure or interruption can leave partial changes. Refresh the catalog before
retrying.

Automatic update checks, permission comparisons,
policy and live Session reconciliation, worktree-specific edits and the wider
assignment matrix below remain open. The [native case](../../tests/native/extensions.mjs)
uses disposable homes, scripted providers and real file writes.

## Target behavior

- Opening from a Session brings the actual folder, including its worktree,
  the profile and any search text to Installed. Leaving the page or
  going Back keeps the draft, caret and place. Do not restore a queued edit
  over a newer draft if the queued message has moved on.
- One local inventory includes disabled, inherited, shadowed, policy-managed
  and unresolved sources. A plugin owns its bundled components. Searching
  for one leads back to its parent. Group matching products for browsing
  only when the publisher and source support it. Names alone never identify
  a deployment. Keep different memberships, versions and logins separate.
- Provider adapters supply supported operations and configuration provenance.
  The engine retains a source identity, installation and revision, provider
  binding, actual scope and last observation. It distinguishes configured
  sources, the effective result for this folder and what a particular live
  Session has loaded. Unknown stays unknown. A running Session's observation
  belongs to that attachment and generation, even on a shared Codex process.
- A profile has a default across projects. A Project can inherit, enable or
  disable a resource for each compatible profile. Inherit removes only that
  override. Choosing a Project filters the view and never changes access by
  itself. All projects summarizes matches. Profile defaults are a separate edit target. Never turn an unavailable
  project-level change into a global one. Policies and provider precedence
  determine what actually wins. An unsupported override explains the limit.
- Use the narrowest supported native operation. Preview the affected profile,
  local or shared file, other readers and any CLI impact before writing.
  A Project choice is not permission to commit a file. Resolve the actual
  folder again at launch. A linked worktree can have a different configuration.
  Reconcile the result with the provider and report any remaining active copy.
  A shared directory is not a means of isolating a single harness.
- Enabling a Skill makes it available. It cannot guarantee that a model will
  invoke it. Where supported, distinguish automatic discovery from explicit
  invocation. Connecting an MCP server grants no extra tool approvals.
  Keep authentication with the target provider. Never transfer credentials
  between profiles or inherit the internal ByteBite endpoint's permissions.

### Discovery and installation

Open Discover from the sidebar on first visit. Group available additions by type. Keep the task collections above them. Collections narrow the list and never install a
bundle on their own. The plus button opens a review. Installed shows existing
copies, including disabled ones. Keep each list's search and type filter when
switching views. Going back from details restores position and keyboard focus.
After a successful install, show the new entry and its access in Installed.
Installing from an unverified repository starts with access off.

Keep the publisher, source, installation method, compatible
profiles and revision visible through review. Use the configured marketplaces
for [Codex plugins](https://developers.openai.com/codex/plugins) and
[Claude Code plugins](https://code.claude.com/docs/en/plugins/install).
For independent Skills, start with a local folder or a repository and ref.
For public MCP discovery, use a curated catalog compatible with the
[MCP Registry](https://modelcontextprotocol.io/registry/about). An index
entry alone says nothing about the safety of the code. Support private
services by direct configuration without publishing their addresses.

Keep search local until the user chooses an external source. Never include
private paths, project names or installed entries in a public search. Before
installing, review the exact source, files, executable components, new access
and target. A shared install and a project assignment have distinct effects.
Inspect each outcome separately so a failed assignment can be retried without
reinstalling a package or widening its access.

### Installed and configuration

Keep Project, harness and type filters together above the list. Each starts
at All and can be reset. Group Plugins, MCP servers and Skills under separate
headings. The combined view summarizes matching harnesses with overlapping
marks and names their scope on hover or keyboard focus. It offers no bulk
switch. Only show an access switch for a specific, supported target. Describe
where the default comes from in details. Keep the list free of routine status
labels. Leave other copies alone. Show a gap between configured and active access until the Session catches up.

Expose only the controls supported by the selected target. Examples include
plugin components, Skill invocation, the MCP endpoint and per-tool access.
Show the scope, CLI effects and any new permission before applying a change.
Changing a server's identity requires separate authentication and a fresh
capability review. Do not transfer grants from the previous endpoint.

### Updates

| Source            | Compare                                                            | Show or do                                                                                                                                  |
| ----------------- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------- |
| Native plugin     | Installed revision and compatible release from its own marketplace | Report the native update policy and review changes to the whole bundle. A bundled Skill follows its plugin.                                 |
| Independent Skill | Recorded source and installed commit against the selected ref      | Show local edits before replacing files. A loose folder without an upstream is local, with no inferred latest release.                      |
| Local MCP server  | Identified package or image against its registry                   | Show the package version or digest and changes to executable, arguments and requested access. Never launch a server to check for a release. |
| Remote MCP server | Service identity and last observed capabilities                    | The operator deploys it. Show connection and changed access separately. A protocol version does not establish software freshness.           |

Opening the page reads local data. Start with explicit update checks. Optionally
check trusted metadata once a day on active use, coalesced across Projects by
source and authorization scope. Honor cache validators, retry limits and
offline status. Distinguish last successful check from an attempt. A failed
source retains its last result with the age and reason. No model request,
installation, credentials in a URL, or command-based catalog refresh on this
path. The harness may update independently. Do not promise version pinning
unless it provides it. See [Claude updates](https://code.claude.com/docs/en/plugins/install),
[OpenCode packages](https://opencode.ai/docs/plugins) and
[Skill metadata](https://agentskills.io/specification).

Review updates per installation, showing current and offered versions, source,
affected Projects, additional access and activation time. Block unattended
changes with uncertain contents, a new hook, changed server, required login
or modified local files. Preserve active work. When a version or permission
change awaits a reload, explicitly show any continued access.

### Composer

Only offer commands, callable prompts and Skills from this Session's harness.
Keep the existing command/text and Skill/pill distinction. Show source labels
for collisions. Offer two choices only if they can be addressed independently.
Bind a selection through queue, restart, steering and dispatch to its original
source and folder. Never silently rebind by name in a moved worktree.

Keep the last good rows during refresh. Invalidate affected catalogs on changes
and ignore late answers from a different target or revision. Do not move the
highlight to another entry when a result disappears. While the initial query
menu is visibly loading or empty, Enter keeps the draft. Escape dismisses it
so normal sending works again. The harness may still parse typed commands.
A true no-match offers Manage extensions. Keep file paths, IME composition,
file mentions and multiline input intact.

## Invariants and failure modes

- No new process, HTTP connection, background polling or model demand for
  opening the inventory. Separate discovery from a connection test. Do not
  start project helpers, hooks or servers in an untrusted folder via slash.
- Keep raw configuration, tokens and credential-bearing replies out of
  renderer data, generic settings, logs and receipts. Refuse collisions with
  the reserved agent endpoint. Apply the original Session permission policy.
- Check the expected revision before a write, preserve unrelated values,
  use conditional writes where supported and read back. On an external
  change, present a new comparison. Recover an interrupted operation by
  inspecting the target before retry. Report partial success per target.
  Reverse only owned changes still matching the applied revision.
- A missing selection keeps the draft or pauses the queue. A failed reload
  never marks a Session as current. Explicitly surface any required sign-in.

## Acceptance

Use the same resource in two Projects and two profiles. Override one cell,
restore inheritance, then change a default. Verify actual access and CLI
effects including a shared config, a policy lock, an untrusted repo, a moved
worktree, two Sessions sharing a runtime, restart, resume and fork. Confirm
an unavailable scope cannot write more broadly. Exercise a failed check,
changed permissions, local edits, a conflicting writer and an older active
Session. Verify a deleted Skill cannot resolve to a namesake on dispatch.
Check keyboard return, both themes and narrow layouts against the eventual
approved preview in the assembled app.

## Proposed: one product across harnesses

The owner liked the direction on 2026-12-27 and asked for agent entry points
in management too, then asked to connect it. MCP servers are connected as
described above, including agent proposals, and so are Skills, GitHub and
folder sources and the MCP Registry. Installing a plugin across harnesses,
and an agent proposing a Skill, are not.
The [preview](../../apps/desktop/src/components/extensions/shared-extensions.fixture.tsx)
simulates every result.

- **Add** takes a name, an HTTPS server, a GitHub repository or a folder.
  One review shows the publisher, the harnesses, the Projects and, on
  request, each place that will change. Results and retries are per harness.
- **Installed** has one row per product. Its details switch each harness,
  hold Project differences and keep file paths folded.
- A **Skill** has one folder that each harness links to. OpenCode also
  reads Claude's folder, so keeping a Skill off there needs its own rule.
- An **MCP server** has one definition and a native entry per harness. Each
  harness owns its sign-in. A **plugin** keeps its native package. A product
  can use a plugin in one harness and Skill files in another.
- **Discover** searches reviewed listings locally. The MCP Registry is asked
  only on request, and its results name an unverified publisher.

Still unproven: Antigravity reading a linked Skill, links on Windows, and
whether an open Session can load a new extension
without a reload.

## Open questions

The owner replaced the Session tab proposal with a standalone destination
on 2026-12-26. The gallery states include `discover`, `installed`,
`configuration`, `install`, `narrow`, `updates`, `reviewUpdate` and
`slashMenu`. They use example listings, capabilities and versions.
Verify additional native operations independently for each harness and scope
before exposing their controls.
