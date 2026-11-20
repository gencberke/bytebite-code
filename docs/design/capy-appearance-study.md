# Capy appearance study

Draft for owner review. This study proposes a visual direction for Sphyrna's
existing components. Compare the candidate with the current appearance using
the same Session data. The design walk-through and native comparison are tracked
in [GEN-30](https://linear.app/gencberke/issue/GEN-30).

## What Capy showed

The reference is the installed Capy 0.9.2 Mac app, observed on 2026-11-20. The
selected theme was Capy, with System resolving to dark and Dither selected as
the background effect. The dark chrome, inset conversation, raised composer
and stronger floating surfaces make the hierarchy clear. The texture is visible
at launch and recedes once there is a conversation. Appearance previews themes
as miniature windows, with separate light and dark palettes.

Capy's outer strip opens threads and app pages. The inner strip opens the active
thread's tools, including Diffs, Files, Setup, Browser and terminal. The model
menu presents a provider-grouped list beside reasoning and usage details.
Search, project setup, Settings, Threads, Issues, Pull Requests, Automations,
Explore and Drive provided additional examples of how the same visual roles
hold across dense and empty surfaces. [Capy desktop](https://docs.capy.ai/desktop)

The installed bundle identifies Electron and React. The compiled stylesheet
identifies Tailwind CSS 4.3.3, its text stack points to Inter Variable, and the
renderer includes Base UI's portal and focus-guard markers. Those are traces of
the underlying runtime and primitives. The palette, dither and shell layout
are application-level design choices. Sphyrna can try them with its existing
Radix, shadcn and Tailwind setup. [Base UI](https://base-ui.com/react/overview)

Projectless Capy chats ran Claude Haiku 5.5 and GPT-6 Luna at Medium effort.
Haiku's expanded tool record showed the command and actual `printf` output.
Stopping a Luna turn returned the composer to its ready state. Haiku's first
turn showed 14 seconds live and 5 seconds after reopening. Treat the labels as
observations of the UI for those turns.

## The Sphyrna candidate

| Area | Direction in the fixture |
| --- | --- |
| Shell | Keep `AppShell`, the Project tree, Pinned and Recents, the two-line Session rows and the status bar. Add one compact strip for open Sessions and the New Session draft. Find Projects in the sidebar or launch controls and open Changes from the Session actions. |
| New Session | Keep the Project, provider and worktree controls above the existing composer. A faint, stationary texture and a raised composer distinguish the empty state. |
| Conversation | Keep `SessionView`, the Turn receipt, the scroll and reading behavior, structured output, code and file cards. Use an inset canvas and quiet surface borders. Reserve the indigo action fill for an enabled Send button. |
| Model and work modes | Keep Sphyrna's model search followed by its effort and options panel, with the existing provider context, permission control and Plan affordance. |
| Requests and Changes | Keep the visible approval choices and receipt. Changes displays uncommitted workspace files with the existing Pierre diff. Both use the current controls and status colors. |

The candidate derives fixture-scoped colors from the existing palette and uses
the existing control sizes, type, focus, elevation and motion recipes. In a
narrow browser preview the sidebar and Changes can open over the conversation.
That layout makes the fixture usable inside Codex's preview pane. The native
window layout is a separate design and parity check. [Sphyrna style guide](STYLEGUIDE.md)

## What Captain suggests for Bots

The test promoted a projectless Luna chat to a private Captain. It kept the
chat history and opened an Overview beside it. A synthetic `DIGEST.md` eventually
appeared in the Captain's Drive and could be read there. Capy showed a failed
step and a delay before the file surfaced. The crew was empty. Automation
exploration reached the unsaved editor. [Capy Captains](https://docs.capy.ai/captains)

For Sphyrna's proposed Bot, the useful pattern is a durable identity and chat
alongside a short work summary, a visible Needs you signal and links to child
Sessions. A child Session can open in the same Session strip. Present the
summary as current after its storage receipt and show pending requests from
their actual state. Bot lifecycle, access and scheduling belong to the future
Bot design. [Bot glossary entry](../glossary.md#agents)

## Compare the fixtures

Run `pnpm --dir apps/desktop fixtures` and select
`components/app-shell/capy-appearance/appearance-study` in the gallery. The
[named exports](../../apps/desktop/src/components/app-shell/capy-appearance/appearance-study.fixture.tsx)
run with fixed Session data and local UI interactions.

| Compare | Existing appearance | Candidate |
| --- | --- | --- |
| New Session | `currentNewSession` | `newSession` |
| Conversation | `currentConversation` | `conversation` |
| Picker, approval, Changes, and 760 px width | | `modelPicker`, `awaitingApproval`, `changesOpen`, `narrowConversation` |

Inspect the pairs at matching widths and in light and dark with Neutral, Warm
and Cool palettes. The original study worktree has local [New Session](../../artifacts/capy-design-study/new-session-comparison.png)
and [conversation](../../artifacts/capy-design-study/conversation-comparison.png)
comparison captures. For a new capture, use the repository's
`ui-capture.mjs` runner with `--only capy-appearance --palettes neutral,warm,cool`.
Record owner choices in the design walk-through and use the parity workflow for
any connected implementation. [UI parity](../workflows/ui-parity.md)
