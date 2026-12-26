# Provider commands and Skills in the slash menu

Status: agreed

[GEN-75](https://linear.app/gencberke/issue/GEN-75) records the built defaults.
[GEN-386](https://linear.app/gencberke/issue/GEN-386) adds the handoff to
Extensions and protects a draft when a result disappears. A selected Skill
must still have the same source category at dispatch, including for a
selection without a path.

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/web/src/components/chat/ComposerCommandMenu.tsx`, `apps/web/src/components/chat/useComposerMenuItems.ts`, `apps/web/src/components/chat/composerSlashCommandSearch.ts`, `apps/web/src/components/chat/ChatComposer.tsx` (menu selection), `apps/web/src/components/chat/useComposerSend.ts` (`/feedback`), `packages/client-runtime/src/providerSkills.ts`, `packages/client-runtime/src/state/threadFeedback.ts`, `apps/server/src/provider/CodexProvider.ts` (871-879), `apps/server/src/provider/ClaudeProvider.ts`, `apps/server/src/provider/AntigravityProvider.ts`, `apps/server/src/provider/ProviderRegistry.ts`, `apps/server/src/provider/Drivers/ClaudeSkills.ts`, `apps/server/src/provider/Drivers/ClaudeSkillDispatch.ts`, `apps/server/src/provider/Drivers/AntigravitySkills.ts`, `apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts` (Skill text, compaction, `/goal`), `apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts` (Skill message blocks), `packages/contracts/src/orchestrationV2.ts` (`parseGoalCommand`, compaction message), `packages/provider-core/src/server/snapshotProbe.ts`. Probes: [provider commands findings](../reference/m2-provider-commands-findings.md).

## Purpose

[GEN-75](https://linear.app/gencberke/issue/GEN-75) (P18, the Skill part of
O22) lets the user run the Session's provider's own commands and Skills from
the composer's `/` menu. The list comes from the running provider, so it stays
current, and each entry runs the way that provider runs it (D-71 item 6).
ByteBite Code adds no commands of its own (R8 is out of M2), there is no Plan
command (D-60), and file mentions are M3 (D-45). Behavior the owner has not
chosen follows T3 Code (D-50); appearance follows the approved composer design.

## Entities

- **Catalog.** One per provider instance and workspace folder, owned by the
  engine. Fields: state (`loading`, `ready`, `failed`, `unsupported`),
  whether a refresh runs, checked time, entries, and the last failure. A refresh keeps
  the previous entries until the new list arrives; a listed catalog stays
  listed, and usable, while its provider is briefly unreadable (a check or
  update runs) and when a read fails. An instance keeps catalogs
  for at most 16 folders: the least recently shown is dropped first and its
  read stopped, but never the one shown last or one a queued message waits
  on. A list a Turn reports counts against the same limit.
- **Entry.** Provider instance, kind (`command` or `skill`), name without the
  slash (it may contain `:` and, for MCP prompts, spaces), description,
  optional argument hint, source, and aliases (matched, never shown). A Skill
  also has the path the provider or discovery reported, when there is one, and
  whether the model may start it itself. Source is one of built-in, project,
  user, plugin (with its name), system or provider (unknown).
- **Skill selection.** An ordered list on a draft, a queued message and a sent
  message. Each item holds the provider instance, workspace folder, Skill name,
  path when known, source and label. It is separate from the text and survives
  restart wherever its message does.
- **Codex operation table.** Fixed entries for Codex, which reports no commands
  of its own (below).
- **Claude deny list.** Names never offered for Claude Code, and the terminal
  screens `system/init` reports in `terminal_slash_commands` (a fixed list, as
  probed). Its members are Open question 1.

### Where each list comes from

| Provider | Commands | Skills | What refreshes it |
| --- | --- | --- | --- |
| Claude Code | The `commands` of the `initialize` reply in that folder, without denied and terminal-only names and without names that are Skills. | Discovery in Claude's project, user and installed-plugin Skill folders marks which listed names are Skills, with `plugin:name` naming, giving path and source; a plugin's install is the user-wide one or the one for this folder. A Skill with `user-invocable: false` is left out even when Claude lists it; a disabled plugin's Skills are not listed by Claude. | Each Turn's launch `initialize` reply and any `system/commands_changed` frame replace the folder's list (the frame also brings MCP prompts). |
| Codex | The `compact` operation is listed. See the [operation table](#codex-operation-table) for other names. | `skills/list {cwds: [folder]}`; enabled entries with a path only, with scope and plugin as source. | `skills/changed` causes `skills/list` with `forceReload`; one that arrives while a read runs reads again after it. |
| Antigravity | The latest `available_commands_update` of a conversation in that folder, without names that are Skills. | Discovery in the folder's `.agents/skills`, then `~/.gemini/config/skills` and `~/.gemini/antigravity-cli/skills`, so a Project Skill wins over a User Skill of its name, giving path and source. | Each `available_commands_update` replaces the list. Before any conversation exists, see Open question 6. |
| OpenCode | The latest `available_commands_update` of a conversation in that folder: OpenCode's own and the user's commands, MCP prompts, `compact`, and the Skills OpenCode found, each as a command, since the list does not say which names are Skills (GEN-302 slice 6, read from the 2.4.5 bundle). | None marked as Skills: they are in the command list. | Each `available_commands_update` replaces the list, also one a Session's runtime reports between Turns, as OpenCode sends when its commands or Skills change. Before any Session, a conversation opened with no prompt, then closed and deleted, so OpenCode's own list of conversations keeps nothing of the read (as Antigravity, Open question 6). |

A name that is both a command and a Skill shows once, as the Skill. Skills
with the same name show once, the first in the provider's precedence order.

### Codex operation table

Built: `compact` ([GEN-73](https://linear.app/gencberke/issue/GEN-73)), listed
first in the menu. Not built yet: `feedback` and `goal`
([GEN-303](https://linear.app/gencberke/issue/GEN-303)); the menu lists
neither, a message that is exactly `/feedback` is refused with the draft kept
("/feedback is not available in ByteBite Code yet. Run codex and use /feedback
there to send it."), and `/goal` reaches Codex as text. The table is the
behavior those issues build.

| Entry | Argument hint | Description | What the app does with a sent message that is exactly this command |
| --- | --- | --- | --- |
| `compact` | none | Summarize the conversation and reduce context usage | Sends `thread/compact/start`. The Turn shows the compaction as [compaction](idle-compaction.md) describes. |
| `goal` | Objective, or pause, resume, clear | Set a goal Codex keeps working toward until it is done | No argument or `edit`: show the current goal, or "No goal is set.". `clear`, `pause`, `resume`: change the goal state. Any other text: set it as the objective (at most 4,000 characters) and start working on it. See Open question 3. |
| `feedback` | Describe the issue (optional) | Send this thread and Codex logs to OpenAI | Sends `feedback/upload` with the conversation and the optional reason. No Turn starts and the draft clears. A notice says sending, sent (with the reference) or could not send. Before the Session's first Turn it is refused with "Send a message before you submit feedback." |

A command is recognized from the text, whether it was chosen from the menu or
typed: a message whose whole trimmed text is `/compact`, `/goal …` or
`/feedback …`, without attachments or Skills. Any other text goes to Codex as
text.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Editing | Type `/` at the start of the draft, or after whitespace, followed by non-space characters or nothing | Open the menu above the composer, filtered by the text after the slash. At the draft start it lists Commands, then Skills. Elsewhere it lists Skills only. |
| Menu open, catalog `loading` with no earlier entries | Catalog becomes `ready` | Rows appear. A highlight on a row stays on that row. Codex's operation rows show from the start. |
| Menu open | Arrow Up or Down | Move the highlight, wrapping at the ends. |
| Menu open, a row highlighted | Enter, Tab or click | A command replaces the `/query` with `/name ` at the draft start and leaves the caret after the space for its arguments. A Skill removes the `/query` and adds a pill after the existing pills; a Skill already selected is not added twice. Focus stays in the text field. |
| Slash menu open, no highlighted row | Enter | Keep the draft and the menu open, including while loading or after a miss. Arrow Down reaches Retry. Escape dismisses the menu and restores normal sending. |
| Slash menu open | Manage extensions | Open [Installed](extensions.md) for this harness and saved Project, keeping the query and draft. A folder without an exact Project match opens profile sources only. Back returns focus to the draft. |
| Menu open | Escape | Close the menu for this `/query` without changing the text. Typing on keeps it closed; a new `/`, or a query that no longer extends the dismissed one, reopens it. |
| Editing, the caret at the start | Backspace | Remove the last Skill pill. |
| Draft with Skills | Remove a pill | The Skill leaves the selection; the text is unchanged and focus returns to the text field. |
| New session draft | Change provider instance or folder | The menu shows that instance and folder's catalog. Pills selected for another instance or folder are removed. A read's answer applies only while it is that catalog's latest read. |
| A `/query` is typed for an instance and folder | The catalog is missing or older than 5 minutes | Refresh it, once per opening of the menu and never per key. A failed refresh is not retried within 10 seconds, and at most 3 times within 5 minutes. |
| Catalog `ready` | The provider reports a change (table above) | Replace the entries. A list reported during a Turn or just after it ends is kept; of several in quick succession only the latest applies. A list from a runtime that was replaced, or went stale when its profile changed, is dropped. |
| Any catalog | The instance is checked again, signs in, updates or changes executable | A listed catalog goes stale and the next opening refreshes it. One without a list (loading, failed or blocked) is read again at once. A removed instance or changed profile drops its catalogs. |
| Draft with Skills | Send | Resolve each Skill in the bound instance and folder's catalog, then dispatch as below. If one is missing, nothing is sent and the draft stays with "<Skill> is no longer available in <provider>." |
| Draft with Skills, the catalog without a list (after a restart, or once the folder's catalog was let go), or reading again after a reported change that the Skill is not yet listed in | Send | Start the catalog's read; nothing is sent and the draft stays with "Reading <provider>'s Skills. Send again in a moment." until it lists. A catalog that cannot be read refuses with its reason. |
| New session draft with Skills, an existing worktree chosen | Send | Resolve each Skill by name in the worktree's folder, where the Turn runs, reading its catalog first as above. A new worktree does not exist before Send; its Skills resolve in the project folder it is made from. |
| Draft with Skills or a command | Queue | The entry captures its text and Skill selection with its other settings. |
| Queued entry with Skills | Dispatch | Resolve each Skill as on Send. If one is missing, pause the queue with the entry kept at the head and that sentence as the reason. Edit can remove the pill, and Delete removes the entry. Without a list the head starts the read and waits; a settled read, a list a Turn reports, or a catalog that cannot be read wakes it. |
| Turn working | Send a `compact` or `goal` command | It never steers. It waits in the queue for the Turn to end. |
| Turn working | Send a message with Skills | It steers where the provider steers ([steering](queued-messages-draft.md)), carrying its Skills as on Send. |

### How a sent message runs

| Provider | A command (text starting with `/name`) | Selected Skills |
| --- | --- | --- |
| Claude Code | Sent as text. A command that answers without a model turn, such as `/context`, shows its answer as the Turn's reply. | The last selected Skill and the text form the message's last text block, `/name <text>`, after any images. With more than one Skill, a text block before it holds the whole message with each Skill written as `/name`. A Skill the model may not start itself, other than the last, is followed by "[The user invoked this skill. Follow the instructions at: <path>]". |
| Codex | The operation table, or text. | `$name` before the text for each Skill, in pill order (Open question 4). |
| Antigravity | Sent as text. | `/name` before the text for each Skill, in pill order. The model reads the Skill itself. |
| OpenCode | Sent as text: OpenCode runs the command, `compact` or the Skill that `/name` names (read from the 2.4.5 bundle). | None: OpenCode's Skills are command rows. |

## Commands and events

- `read_command_catalog(instance, folder, force)` is a read, like the branch
  list, not a saved command: opening the menu writes nothing. It starts a
  refresh when the rules above call for one; `force` starts one now, for Retry.
  It is refused while the app quits or after history storage failed.
- A message refused for its own reason (an archived Session, a draft that
  changed, a Turn that can no longer be steered, a queued entry that cannot
  steer) gets that reason and starts no catalog read.
- Quitting asks running catalog reads to stop and waits for them alongside the
  rest of shutdown, at most 2 seconds, so a read that cleans up in time closes
  what it started (Antigravity its probe conversation). A stopped OpenCode read
  opens no conversation, and has 1.2 s in all to learn and remove one it
  opened, so it ends inside the wait. A read still running then is aborted
  and Quit waits for the abort: its provider process ends with it, a Claude
  one after its exit grace ([Claude spec](claude-code.md#ending-a-claude-process)),
  and an Antigravity probe conversation it had not closed may stay in agy's
  history (GEN-298, GEN-302, sixth outside review). One still running when
  Quit's own limit ends shutdown first is aborted without that wait.
- `CommandCatalogChanged(catalog)` is published on every change of state or
  entries, and `CommandCatalogRemoved(instance, folder)` when one is let go.
- Send, queue and `EditQueuedMessage` carry the Skill selection beside the text
  and attachments. Edit replaces text, attachments and selection together.
- Saved history records a user message's Skill selection, and the timeline
  shows it with the message: a faint mono line of `/name` tokens opens the
  bubble before the text (the owner's choice B, 2026-12-06), and Copy copies
  that line with the text. A queued message shows its pills; one that is only
  Skills shows them in the text's place.
- A queued edit whose message starts or leaves meanwhile puts the edited text
  and Skills in the draft.
- Feedback reports sending, sent with its reference, or failed with the reason.

## Invariants

- Opening, filtering and closing the menu, and choosing a row, start no Turn
  and write nothing to a provider.
- The menu shows only entries of the Session's provider instance and workspace
  folder. The Session view and New session both show this catalog.
- No ByteBite Code command appears.
- A denied or terminal-only Claude name is never a row.
- A name never shows twice: a Skill hides a command with its name.
- Literal text is never rewritten: only a pill becomes a Skill, and the app
  changes no `/` or `$` the user typed. Only the three Codex operations are
  read from text.
- A command row is offered only at the draft start.
- A queued Skill selection survives restart and resolves only in the instance
  and folder it was captured for, never against a same-named Skill elsewhere.
- A Skill that cannot be resolved is never sent as plain text instead.
- While a refresh runs, the earlier entries stay listed.

## Failure modes

- **Discovery failed** with no earlier entries: the menu says it could not load
  the provider's commands and offers Retry, reachable by keyboard. With earlier
  entries it keeps them and shows no error.
- **Provider not usable** (not installed, signed out, version refused): the menu
  shows the provider's own reason and no rows.
- **Unsupported**: a provider with no way to list commands shows
  "<Provider> does not list commands."
- **Empty**: the provider reports nothing in this folder, or nothing matches
  the query; each has its own sentence.
- **Stale Skill** at Send or dispatch: as in the table above.
- **Provider rejects** an accepted command or Skill: a failed Turn whose
  message still shows its Skills.
- **Stop before dispatch**: nothing runs. A queued entry stays queued.
- **Restart**: drafts, queued entries and history keep their selections; the
  catalogs are rebuilt.

## Differences from the reference

- T3 Code shows a Skill as an inline token in the text, written `$name`; the
  approved design shows pills before the text, so a Skill has no position in
  the text. Dispatch treats the pills in order as T3 Code treats tokens.
- T3 Code's menu also holds its own commands (`/model`, `/side`, `/btw`,
  `/clear`) and a usage command. D-71 leaves them out with R8.
- T3 Code also opens a Skills-only menu on `$` (Open question 7).
- T3 Code sends Antigravity Skills as `$name`; the probes found `/name` and
  `$name` behave the same, and `/name` matches the listed form.
- T3 Code's per-row "/skill:" prefix and source badges are presentation; the
  approved design decides the row.
- Rich inline references to files and earlier replies stay later (O22).
- T3 Code reads the list when the composer shows a provider and folder. Here
  the menu's first `/` reads it, so opening a Session or New session starts no
  provider process (D-39's passive startup stays the only one) and a quiet
  window costs nothing.

## Open questions

1. **Which Claude names are hidden?** T3 Code hides only Claude's `clear`,
   because it offers its own. Recommend hiding names that duplicate a composer
   control (`model`, `effort`, `fast`, `config`, `output-style`), names that
   change the conversation behind the Session (`clear`, `rename`), terminal
   screens (`color`, `focus`) and the names the probe saw in
   `terminal_slash_commands` (`reload-plugins`, `doctor`), matched by name and
   alias. The list is fixed: the app does not read `system/init` for it. This
   keeps the Session's model, title and continuation true to what the app
   shows.
   *Built as recommended overnight (GEN-75).*

2. **What happens when a hidden name is typed by hand?** T3 Code sends it.
   Recommend refusing at Send with the draft kept and one sentence naming the
   composer control, for the names in question 1 except terminal ones, which
   Claude answers harmlessly itself.
   *Built as recommended overnight (GEN-75).*

3. **Codex `goal` now or later?** It needs goal state, a first goal Turn with
   the Session's settings, Stop during activation and the Turns Codex then
   starts on its own (O15), which the [runtime spec](provider-runtime-lifetime.md)
   leaves out. Recommend shipping `compact` and `feedback` in GEN-75 and `goal`
   as its own issue with O15's goal Turns
   ([GEN-303](https://linear.app/gencberke/issue/GEN-303)).
   *`compact` built with compaction (GEN-73); `feedback` is refused as not
   available yet; `goal` is GEN-303. See GEN-75.*

4. **Codex Skill as `$name` text or as a Skill input item?** T3 Code sends
   `$name` text. Both work (probed). Recommend the Skill input item with the
   listed path: it names exactly the Skill the pill shows when two scopes share
   a name, and the model does not see a stray `$name`.
   *Built as recommended overnight (GEN-75).*

5. **A Skill found on disk that the provider does not list.** T3 Code shows it.
   Recommend showing only what the running provider lists, as D-71 asks;
   discovery only marks which listed entries are Skills and supplies path and
   source.
   *Built as recommended overnight (GEN-75).*

6. **Antigravity before its first Turn.** Its list arrives only in a
   conversation. Recommend opening a conversation with no prompt to read it, if
   a probe shows this leaves no empty conversation in the user's Antigravity
   history; otherwise the menu says commands appear after the first message,
   and the live runtime fills the catalog from then on.
   *Built as recommended overnight: once opened, the probe conversation is
   closed on every path, also when no list arrives in time (GEN-75).*

7. **The `$` Skills menu.** T3 Code opens a Skills-only menu on `$` anywhere in
   the text. Recommend leaving it out for now: `/` already offers Skills
   everywhere, and a typed `$name` reaches Codex as Codex reads it.
   *Built as recommended overnight (GEN-75).*

8. **Antigravity's own `plan` entry.** D-60 says the composer has no `/plan`
   command, and Antigravity lists a `plan` entry of its own (Claude Code and
   Codex list none). Recommend hiding it, since it may switch Antigravity's
   permission mode behind the Session. No other Antigravity entry is known to
   change the Session's settings.
   *Built as recommended overnight (GEN-75).*

## Acceptance

Choose a provider command and a Skill where supported. Exercise an unavailable catalog and verify that a failed lookup cannot send or discard the draft.
