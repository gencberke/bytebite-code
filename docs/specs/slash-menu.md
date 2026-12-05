# Provider Skills and app commands in the composer

Status: draft

Upstream reference (read-only): T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`, `apps/server/src/provider/CodexProvider.ts`, `apps/server/src/provider/Drivers/ClaudeSkills.ts`, `apps/server/src/provider/Drivers/ClaudeSkillDispatch.ts`, `apps/web/src/components/chat/ComposerCommandMenu.tsx`, `packages/effect-codex-app-server/src/_generated/schema.gen.ts`.

## Purpose

GEN-75 / GEN-46 (P18, O22, R8) lets the user select a provider Skill or invoke an app action from the same composer menu. `components/composer/slash-menu.tsx` and the design fixtures supply the presentation. The real composer, captured queue payload and adapters need typed Skill selection and dispatch.

## Entities

A command has a stable app action ID and enablement. A Skill belongs to an instance, workspace and catalog generation, with provider identity, name, scope, description and invocation target. A draft holds ordered removable selections independently of its text. The menu lists Commands before Skills.

## States and transitions

| Current state | Trigger | Result |
| --- | --- | --- |
| Editing | Type slash at a command-token boundary | Open above composer, filter both sections by the typed query. Keep app commands available while provider discovery runs. |
| Open | Arrows, Enter/Tab or click | Move highlight or choose the enabled row. A command consumes its trigger and opens the corresponding app action. A Skill consumes its trigger and becomes a pill. Return focus to composer after selection or closing the action. |
| Open | Escape | Dismiss for this draft query without submitting or removing text. Editing a fresh trigger can reopen. Backspace at start removes last pill. |
| Discovery active | Change instance or workspace | Invalidate old results and selection eligibility. Apply only matching responses. An empty catalog, unsupported provider and failed discovery have distinct states. |
| Draft with Skill | Send or queue | Resolve the exact captured target under the bound instance and workspace. Include selection, argument text, attachments and settings in the accepted input. Never silently dispatch plain prose after a resolution failure. |

## Commands and events

List Skills(instance, working directory, refresh), catalog changed(scope), select/remove Skill, invoke app command(id), send captured input. Codex requests `skills/list` for the directory and emits native Skill input with name and path alongside text. Invalidate on Skill changes. Claude discovery before first Send can inspect the effective config, project and enabled plugin Skill locations as upstream does. Respect provider precedence, namespacing, disabled plugins and user-invocable metadata. Claude 2.1.330 advertises separate string arrays for Skills and slash commands at initialization. Its CLI help documents slash invocation and a flag disabling both. Use available runtime names to filter candidates. Ordinary CLI commands are not provider Skills. An init name alone supplies neither a path nor a scope. Claude expands one leading `/name` text block with trailing arguments.

## Invariants

Browsing and selection alone spend no Turn. Commands never reach a provider as prompts. Same-name app and provider rows keep distinct identities. A queued selection survives restart and cannot bind to an identically named target in another instance. Literal slashes outside menu selection remain ordinary text.

## Failure modes

Show Retry on discovery error. A stale or missing target leaves the draft intact or holds the accepted queue head with an explanation. Cancellation before Send executes no Skill. A provider rejection after acceptance is a failed Turn with the selected Skill identifiable in history.

## Differences from the reference

T3 supports rich inline references and approximates earlier Claude Skills when several are selected. O22 defers typed inline references. Installed Codex CLI 0.172.0 contains the discovery endpoint, and Claude Code 2.1.330 exposes init metadata, slash command handling and user-invocable filtering. These are interface observations. Successful dispatch on these installations still needs real-app acceptance.

## Open questions

The owner decided on 2026-12-06 (D-71): the menu offers the provider's own commands, not only Skills, listed from the running provider so they stay current; the app adds no commands of its own for now, and there is no Plan command (D-60). The sections above still describe the earlier scope of Skills plus app commands and say that ordinary CLI commands are not offered. They are rewritten from the research in [GEN-75](https://linear.app/gencberke/issue/GEN-75): which commands each provider reports, which work without a terminal, and how Antigravity's `available_commands_update` maps.

How should Claude handle a second Skill? Recommend one selected Skill per Claude message and explain the limit on a second selection. Native expansion then matches what the composer promises.

Research of 2026-12-06: [provider commands and Skills](../reference/m2-provider-commands-findings.md). Claude Code and Antigravity report their own lists, with Skills in them; Codex reports Skills only, so its operations need a short fixed table; a few Claude commands must be hidden because they duplicate the composer or change the conversation behind the Session.
