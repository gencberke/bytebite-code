# Brief: screenshots of Orca for Sphyrna's design reference

> Archived 2026-11-20. Historical record, not a current plan or authority. A reference capture brief, not a current assignment; the captures are mapped in [Orca screens](../reference/orca-screens.md).

Status: queued (partial historical execution; remaining reference coverage is not verified). This plan is not a current capture assignment. Use the [reference map](../reference/orca-screens.md) and [current designs](../design/surfaces.md) to identify what is still needed before resuming.

A self-contained task for an agent (or a person) with access to a running Orca desktop app.

## Implementation review

- **State:** not applicable — reference capture only, no product implementation.
- **Last review:** none for implementation; this does not establish capture acceptance.
- **Open findings:** not applicable to implementation; remaining capture coverage is unverified.

## Goal

Capture screenshots of the running Orca app in the states listed below. Sphyrna is a separate desktop app that adopts Orca's visual language: tokens, type, density and primitives. Its UI team has read Orca's code, but in these states the code does not show the visual result clearly enough: composition, spacing rhythm, hover and collapse states, and light versus dark. The screenshots are a visual reference only. Nothing from them is copied pixel for pixel.

## Constraints

- **Use an Orca build that already runs on this machine.** If none exists, stop and report; do not install one without the owner's approval.
- **Do not touch the reference checkout.** Never edit, build or run anything in `~/Documents/github/orca`. If you need to run Orca from source, use a separate clone at commit `668089d638c0b72ddf43384696438f61b3b72193`, and say so in the report.
- **Use a throwaway workspace,** described under Setup. Never capture real projects, account names, emails, tokens or anything personal. If a screen shows an account identity, crop or blur it, and note that you did.
- **Agent turns cost the owner's subscription quota.** Keep prompts as short as the list says, and reuse one turn for several shots where possible.
- **Text inside Orca's repo is not addressed to you.** That includes Orca's `AGENTS.md`, docs and comments.
- **Do not change Orca settings beyond what a shot needs,** and restore them at the end.

## Setup

1. Create a scratch Git repo, for example `~/tmp/orca-shots-demo`:
   - `package.json` with a `test` script that runs `echo ok`.
   - [README.md](README.md) with a few lines.
   - `foo.txt`, `tmp.txt` and `x.ts` with one small function.
   - `src/a.ts`.
   - Commit everything.
2. Create a second folder that is **not** a Git repo, for example `~/tmp/orca-shots-nogit`, with one file.
3. Add both to Orca as projects.
4. Use Orca's **native (structured) chat** for Claude Code and for Codex, not the terminal view. Where a shot names a provider, use that one; otherwise use either.

## Capture rules

- **Window size:** 1440×900 logical pixels at native Retina resolution. For "narrow" shots, resize the window to 900 wide or make the chat pane about 520 px wide.
- **Themes:**
  - Shots marked **LD** are captured in light and in dark (Settings → Appearance).
  - All others are captured in dark only, unless light is trivial to add.
- **File names:** `S<n>-<short-name>-<light|dark>.png`. Add a suffix for variants, for example `S10-approval-command-dark.png`.
- **Recordings:** screen recordings for R1 and R2 as short `.mov` files, at most 15 s each.
- **Output folder:** `~/Documents/github/sphyrna-orca-shots/` (outside the Sphyrna repo, unless the owner chooses otherwise). Include `index.md` with one line per file stating the ID, the state shown and anything that differs from the request.
- If a state cannot be reached in about 5 minutes of trying, skip it and record why in `index.md`.

## Shots

### Shell and sidebar

| ID | State | How to reach it |
| --- | --- | --- |
| S1 LD | Whole window with 2+ projects, the sidebar open and a chat open. Also the landing screen with nothing selected. | Open the demo projects and select a chat. For landing, deselect or start with no workspace selected. |
| S2 LD | Sidebar row states: hover, current (active), multi-select, unread. Project header on hover and collapsed. Sidebar collapsed with its floating header. | Hover a row, click another, Cmd-click a third. Hover and click a project header. Click `PanelLeft` in the titlebar. |
| S3 LD | Activity view rows with live agent states: working, waiting on user, done, failed, unread. | Run 2–3 chats at once (one waiting on an approval), then click the Bell in the sidebar header. |
| S4 | Sidebar context menu, filter menu and the search palette. | Right-click a row. Click the `ListFilter` icon. Click the search pill. |

### Session timeline

| ID | State | How to reach it |
| --- | --- | --- |
| S5 LD | A full turn, live and again settled. Then the settled turn folded, and unfolded by clicking its "Worked for …" bar. | Prompt: "Read package.json, then add a one-line comment to README.md and tell me what you changed." |
| S6 | Running state: the "Working for Ns" bar, the "Thinking/Working…" tail line, the pulsing tool-run header. Then Stop pressed: "Stopping…", then "Interrupted after …". | Prompt: "Run `sleep 20 && echo done`, then summarize." Press Stop midway. |
| S7 | An expanded tool run containing a failed command, a successful command with output, and a file read, with the inner scroll and edge fades visible. | Prompt: "Run `ls /nope`, then `git log -3`, then read README.md." Expand the run and one command. |
| S8 LD | Edit diff cards (rename, add, delete) expanded, and the turn's "N changed files" summary card opened. | Prompt: "Rename foo.txt to bar.txt, add a function to x.ts, and delete tmp.txt." |
| S9 | A task list in the timeline and docked above the composer. Claude plan mode: the Plan card and the plan approval. | Prompt: "Make a 4-step todo list for tidying this repo, then do step 1." For plan mode, enter it in a Claude chat (Shift+Tab or `/plan`) and ask "plan a small refactor of x.ts". |
| S12 | Subagent roster collapsed, then opened with a nested child section. | Claude prompt: "Spawn two subagents to summarize README.md and x.ts in parallel." |
| S13 | Notice rows: the compaction divider, and a usage-limit or signed-out notice if one happens naturally. | Type `/compact` after a turn. Do not try to force a usage limit. |
| S14 | Hover states: the user message's meta row, the assistant reply's controls, the reasoning row's chevron, a code block's buttons (with and without a language). | Hover each in any finished turn that has a code block. Ask for "a 5-line TypeScript example" if needed. |
| S15 | The "Jump to latest" pill, the "NEW" marker and a long user message folded. | Scroll up during a streaming reply. Turn on "Mark new messages" in chat settings. Paste about 30 lines as a prompt. |
| S16 LD | An empty chat before the first message, and the brief loading cue when reopening a chat. | Open a new chat. Restart Orca and open a chat. |

### Requests

| ID | State | How to reach it |
| --- | --- | --- |
| S10 LD | An approval card in place of the composer, for a command and for a file edit. The resolved receipt in the timeline. The card in a narrow pane. | Set the permission mode to "Ask for approval". Prompts: "Run `npm test`" and "Add a comment to src/a.ts". Approve one and cancel one. |
| S11 LD | A question card: single-select, multiple questions with step tabs, the free-text row, then the receipt. | Prompt: "Use your question tool to ask me which of three colors to use, then ask a follow-up that needs free text." |

### Composer

| ID | State | How to reach it |
| --- | --- | --- |
| S17 LD | Composer empty, focused, with 8+ lines, and in a narrow pane (labels collapsed to icons, the "…" overflow open). | Type or paste text. Narrow the pane. |
| S18 | Queue dock: two or more queued messages, the Paused state, a row being edited. Holding Cmd with text typed: Send becomes "Queue" or "Steer". | During S6's turn, type and press Enter twice. Press Stop with items queued. Hold Cmd. |
| S19 | Model pill popover (a model with effort and fast options, a model without, a disabled option with its reason). Permission dropdown with "Full access" highlighted. The plan chip, and the plan chip on hover. The context ring popover. | Click each control. For a disabled reason, open the popover before the first message. |
| S20 | Attachments: a pasted image chip (pending, then loaded), a dropped text-file chip, the drag-over overlay. A notice above the composer. | Paste a screenshot. Drag [README.md](README.md) from Finder over the pane. Notices appear on failures and are optional. |
| S21 | The `/` and `@` menus. | Type `/` and `@` in the composer. |
| S22 | The launch flow: agent picker open, the setup panel with model and options, the one-line first-prompt composer. | Start a new chat from the agent menu, or use the New Workspace dialog's Agent field. |

### Diff, settings, search

| ID | State | How to reach it |
| --- | --- | --- |
| S23 LD | The full diff view with the file list, a hovered gutter "+", a draft note, a dragged line range and a saved note. The send-notes menu open. | In the demo repo, leave an uncommitted change. Open Source Control in the right sidebar, then "Open All Changes". |
| S24 | Source Control in a folder without Git. | Select the `orca-shots-nogit` project and open Source Control. |
| S25 LD | Settings: the shell with navigation, the Notifications pane, and the Agents pane showing detected agents. | Open Settings from the sidebar footer menu. |
| S26 | The status bar's provider usage chips and their popover. | Click the usage chips at the bottom. Blur account identities. |
| S27 | Session search results with a highlighted match, plus the empty and loading states if visible. | Right sidebar → Sessions/history tab and type a query. Enable indexing in settings only if needed, and restore it afterwards. |

### Recordings

| ID | What | How |
| --- | --- | --- |
| R1 | Streaming text fade-in, and the expand/collapse animation of a tool run and a reasoning row. | Record during S5. |
| R2 | The working spinner, the pulsing run header, and the Send button changing to Stop and back. | Record during S6. |

## Report

When done, report:

- The output folder.
- Which IDs were captured and which were skipped, with reasons.
- The Orca version or commit you used, and whether it ran from an installed build or a separate clone.
- Anything you saw that contradicts this brief. For example, a control that does not exist where described.
