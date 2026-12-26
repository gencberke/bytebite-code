# How T3 Code asks a side question

Source review for [GEN-374](https://linear.app/gencberke/issue/GEN-374),
2026-12-26. The [pin](README.md) is `bbdc7dca32`. The local checkout moved
to `469edb64a7`. I also checked the
[upstream guide](https://github.com/pingdotgg/t3code/blob/00381a7e8c8e1166e7832df643d07326f1afbcea/docs/user/thread-sidebar.md#side-chats)
and the dispatch and opening paths at `00381a7e8c`. No reference app or
provider was run.

## Opening, finding and leaving

The pinned guide describes Bring back to an idle parent. The later guides
describe adding context to the parent or mentioning a side chat. At upstream
HEAD, selecting a passage also works in an HTML preview. The distinction
between entry points matters for preserving work.

| Action | What happens |
| --- | --- |
| Open from + in the right panel | A tab holds its own conversation and composer. The main Session stays visible. |
| Ask about a selection | A quote goes into the side draft. The parent draft stays intact. |
| Send a question with `/side` or `/btw` | The question goes directly to a new side chat. A start already in flight blocks another start. |
| Switch away and return | Thread details can reopen a used chat under its parent. It stays out of the main sidebar. The tab exposes running and pending input through its accessible name as well as a dot. |
| Close an unused chat | It can be deleted. Archive and deletion follow the parent. A draft with no sent message deserves an explicit retention rule here. |

Sources at the local revision under `apps/web/src/` include
`components/RightPanelTabs.tsx`, `components/chat/{RightPanelSurfaceContent,SideThreadPane}.tsx`,
`components/chat/useSideChat.ts` and `lib/sideChatPane.ts`, also checked
upstream. On an uncertain first dispatch, the client remembers the target,
command and message identities and checks for the original result before
another send. Closing a freshly opened tab must not race its first send.

The upstream [embedded pane](https://github.com/pingdotgg/t3code/blob/00381a7e8c8e1166e7832df643d07326f1afbcea/apps/web/src/components/chat/SideThreadPane.tsx)
adds a title, Add to chat and Delete underneath the tab strip. Add to chat
attaches a reference to the used conversation in the parent's draft. It
does not copy one answer. The parent can exclude the pane from its keyboard
handlers. If the inner editor disappears while typing, the pane takes focus
so the rest of the sentence cannot land in the parent. Test this during
loading and errors as well as normal tab switches.

## While the main Session works

At `00381a7e8c`, under `apps/server/src/orchestration-v2/`:

- `Orchestrator.ts` resolves the stable history separately from subsequent
  activity. `CommandPolicy.ts` considers native fork support, source identity,
  whether the source is busy and the required Turn boundary. Both
  `Adapters/CodexAdapterSupport.ts` and `Adapters/ClaudeAdapterSupport.ts`
  advertise busy-source support. A portable history transfer is another
  possible route when supported. These declarations do not verify ByteBite's adapters.
- The additional activity digest excludes queued and rolled-back Turns. On
  the parent's first Turn there may be no earlier stable point. Then the
  digest alone supplies the conversation context. `ContextHandoffService.ts`
  reads recent items in pages of 32 and fits the digest, instructions and
  omission notice into 8,000 characters. This limit applies to the digest
  alone. A native fork or portable history can carry additional context.
- The prompt distinguishes answering the question from continuing the
  parent's work. It also points to a live read tool. That instruction does
  not restrict file access. T3 Code starts with the parent's permissions.

ByteBite's [ordinary fork](../specs/session-fork.md#the-first-send) refuses
first Send while the source works. See `validate_fork` in
`crates/bytebite-code-engine/src/session_fork.rs` and
`busy_deleted_and_cancelled_forks_never_submit_a_prompt` in its integration
tests. A new panel alone cannot remove that wait. The
[side chat proposal](../specs/side-chat.md) keeps that guard intact and
defines the context and permissions of the separate question explicitly.
