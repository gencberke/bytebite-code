# Multi-Session workspace

> Archived 2026-12-27 from `docs/plans/multi-session.md`. [GEN-329](https://linear.app/gencberke/issue/GEN-329), [GEN-366](https://linear.app/gencberke/issue/GEN-366) and [GEN-367](https://linear.app/gencberke/issue/GEN-367) closed as Done on 2026-12-26. Current behavior lives in [Projects and Sessions](../specs/projects-and-sessions.md#multi-session-navigation). Note that the two-pane limit and narrowing tools had author tests and macOS WebKit captures after the 2026-12-23 independent review, and inherited history/archive Undo across panes had no separate native proof recorded in this plan.

Status: active. Candidate ready for owner review. The owner assigned [GEN-329](https://linear.app/gencberke/issue/GEN-329),
[GEN-366](https://linear.app/gencberke/issue/GEN-366) and
[GEN-367](https://linear.app/gencberke/issue/GEN-367) together. Design and
physical acceptance remain with the owner. No installation, publication or live calls.

## Sequence and ownership

The workspace lead owns integration, the layout, selection, drag routing,
spec, native proof and completion. The sidebar, Composer and real-source
projections have separate implementers. Independent design and QA review
the assembled change. See [Projects and Sessions](../specs/projects-and-sessions.md)
and [shell](../design/surfaces.md#shell-and-sidebar).

1. Preserve tab placement, reordering, Escape, rename and text selection.
   The window owns one pointer gesture, even when the floating sidebar withdraws.
   A strip takes precedence over the conversation. A sidebar drop on a
   Composer edits only its draft. Other conversation drops preview a half.
2. Reuse the sidebar and footer without resizing the conversation. Preview
   the latest Turn with bounded reads, without selecting or marking read.
   Then add removable Session links that use the existing agent endpoint.
3. Keep one tab group or two side by side or stacked. A Session appears only once.
   Each visible group reads its own history, Requests, Changes, Files and
   background tasks over the same connection. One owner keeps draft contents,
   attachments and pending commands by target across moves and closures.
   Only the focused pane owns window shortcuts and native file drops.
4. Compare the first split, a third Session joining a pane, tools and drafts
   in both panes, a cross-pane move, cancellation and a reference with pending
   composites. Recheck after integrating current main. Linear carries the
   evidence and the outstanding physical and visual decisions.

## Checks

Use the focused navigation, Composer, pane projection and sidebar tests,
the scripted native history-selection and multi-session flows and fixture
captures. Verify passive actions make no provider requests and an explicit
send makes one. Inspect the staged quick selection and run it. Keep all
builds and checks serial after the usage work. The installed app is unchanged.

## Candidate and limits

The owner specified all three drop targets and moving existing tabs. On
December 23, 2026 the owner limited the split to two panes, replacing repeated
splits, and asked for tools that narrow the conversation instead of covering
the composer. The T3 Code checkout at `ef11ba5684` informed the narrow panel
treatment (`apps/web/src/components/chat/ChatRightPanel.tsx`). Its right
panel alone does not specify the multi-pane gesture. The proposed composites
are listed in the [checkpoint](../design/ui-implementation-checkpoint.md).

On Windows, the scripted WebView2 scenarios covered drag cancellation,
ordering, editing a title, copying a saved message, delayed selection,
deletion, both sidebar views, a floating Activity drag, the four preview
directions, independent tools, shortcut focus, restoring the reading position
in an expanded message and one explicit send to the intended Session. The
agent endpoint test covered bounded, paged reads. No live provider was used.

On Windows the memory guard stopped the separate tabbed-side-panel component
test at 1662 MB. The shortcut focus defect reproduced in the assembled app
and passed after routing the shortcut through the active pane. On macOS the
test passes at 316 MB. Failing one of its focus assertions on purpose grew it
to 2.6 GB, because Node printed the whole jsdom window for the error. That
likely explains the Windows stop. `tests/dom-assertions.mjs` now names the two
elements instead. The test still needs one Windows run.
Inherited history and archive Undo across panes have no separate native proof.
The owner still reviews the visual direction and physical mouse or trackpad
behavior together on the candidate. No install or release is implied.

## Implementation review

- **State:** no blocking findings
- **Last review:** December 23, 2026. Independent Codex QA agent `qa`
  (GPT-6.3 Astra, medium) reviewed the implementation and tests from
  `6a3cbbf0` through staged tree `75e489d81b6f37fd96b125551d47d8e5c4b26fd4`.
  Follow-up covered late first sends and selection, focus, tab uniqueness,
  shared draft ownership, archive and inherited history. Separately,
  Codex design agent `design` (GPT-6.3 Astra, medium) compared the proposed
  composites with WebView2 in both themes. The last-tab preview now accounts
  for the promoted sibling and the two neighboring tools were shown together.
- **Since then:** the two-pane limit and the narrowing tools have the author's own
  tests and WebKit captures on macOS, and no independent review.
- **Open findings:** none blocking. GEN-329, GEN-366 and GEN-367 retain
  physical and visual acceptance and the verification limits above.
