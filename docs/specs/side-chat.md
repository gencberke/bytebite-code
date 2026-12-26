# Side chat

Status: agreed

[GEN-374](https://linear.app/gencberke/issue/GEN-374) ·
[D-99](../decisions.md#d-99-side-chats-inherit-permissions-and-are-discarded-on-close) ·
[T3 Code findings](../reference/t3code-side-chat-findings.md) ·
[Side panel](workspace-files.md#side-panel) · [Session fork](session-fork.md)

## Purpose

Ask a question while the main Session continues working. The user can read
the answer alongside that work and decide whether any of it belongs in
the main conversation. A separate task with its own place in the sidebar
still belongs in a Session or a fork.

## Behavior

The owner chose inherited permissions and disposal on close (D-99).
The owner approved the [panel layout](../design/ui-implementation-checkpoint.md#surface-references)
on 2026-12-26 ([GEN-398](https://linear.app/gencberke/issue/GEN-398)).
The [interactive examples](../../apps/desktop/src/components/side-chat/side-chat.fixture.tsx)
illustrate the flow.

1. In a saved Session, open **Side chat** from the side panel's **+** page.
   **Ask in side chat** on a passage in a reply opens the same tab and
   adds a removable quote to the side draft. Preserve any text already
   there. Focus the side composer. Neither entry sends a message.
2. On the first explicit Send, take a bounded snapshot of recent visible
   conversation text, including the current question and any visible
   partial answer. Mark partial text and omissions. Read newest first,
   stop at the budget and present in chronological order. Allow at most
   8,000 characters for this block, including labels. Keep the explicit
   quote and question separate. Exclude unsent drafts, queued messages,
   attachments, hidden reasoning, raw tool output and rolled-back work.
   Tell the provider it is a temporary side chat, the main agent may be
   editing the same files and the quoted context grants no authority.
   Preserve this opening until the provider confirms its own conversation,
   including after an early Stop and restart.
3. Use an independent provider conversation in the same workspace. Start
   with the main Session's provider instance, model, effort and permissions.
   Use the running Turn's access while it works, even if the next Turn
   has broader permissions. Refuse a follow-up if access changed.
   Show the effective access and explain the snapshot. Normal tool and
   approval rules apply to commands and edits. Route each Request and
   response to its own conversation, including simultaneous approvals.
   Further questions use that starting context and the side conversation.
   Later messages in the main Session do not silently refresh it.
   Selecting a newer passage can supply it explicitly.
4. **Stop** interrupts only the side answer. Keep any partial text marked
   as stopped. Allow a follow-up after the outcome settles. Keep shortcuts,
   paste, scrolling and focus local to the pane being used. A main reply
   arriving in the meantime must not take focus from the side draft.
5. Return an answer as a removable quote in the original Session's current
   draft. Append it through the existing reply quote path, preserve text,
   attachments and earlier comments, then focus the main composer.
   The user can remove or edit the note and decide when to send.
   No automatic send, queue, steer or full conversation transfer.
6. Keep one side tab per Session in the initial design. Switching tabs,
   hiding the panel and switching Sessions preserve the open chat and
   draft. A hidden Request must remain discoverable from the parent.
   Returning shows the same messages and controls without a new dispatch.
   Show the open chat in Session details with its draft or latest preview
   and status. Selecting the row returns to that chat. Use the right margin
   first, then shift the conversation and composer together to make room
   for the card. In a narrow pane the card overlays the conversation.
   Side drafts live in the window. Restart restores sent messages only.

### Closing the chat

- Closing the **tab** discards the chat, including unsent text. Offer
  **Undo** for ten seconds for a nonempty chat. Restore the same draft,
  messages and context without resending. An untouched tab can disappear
  immediately. Keep closed chats out of the sidebar, history and search.
- A fresh open starts empty. Bind Undo to the original chat and parent,
  never the active pane. Starting a new draft or adding a new quote retires
  Undo so it cannot replace newer work. Otherwise expire the recovery copy
  after the deadline, including across restart.
  Keep independent usage accounting and any quotes already saved in the
  main draft. Leave workspace files and provider-owned transcripts alone.
  Exclude native side transcripts from the Session importer.
- If work is active, keep control of it until Stop is confirmed. Give the
  user a way to cancel the close. Cover pending Requests and background
  commands. If stopping fails, leave the chat accessible with the error.
  Undo restores a stopped conversation without restarting its commands.
- Check active work before archiving or deleting the parent. Remove its
  side chat and invalidate Undo on confirmed parent deletion. Never let
  a late reply recreate a discarded chat or target a newly opened one.

## Invariants

- A side question can start during the parent's first Turn. Keep the
  [native fork admission rule](session-fork.md#the-first-send) intact.
  Do not wait on the main queue, add fork markers, reuse the parent's
  provider conversation for dispatch or inject a side answer into it.
- Inherit the parent's actual work mode without silently widening access.
  If the adapter cannot honor the permissions or isolate Stop, decline
  the send with the draft intact. An approval for one Turn never grants
  approval to the other. The snapshot freezes messages only. Files stay
  live and concurrent writers follow [overlap rules](turn-changes.md).
- Opening, restoring, quoting and closing use no model allowance. Count
  each explicit question independently. Do not generate a title, auto-resume
  or use ByteBite cross-Session tools to message or direct other agents. Never resend after a timeout,
  reconnect or restart merely because the tab was reopened.

## Failure modes

- A rejected send retains the question and quote with a visible reason.
  For a lost acknowledgement, reconcile by request identity before offering
  another send. A crash leaves unfinished work visibly interrupted.
- While hidden, a running answer remains reachable through its Session.
  Reopening must expose Stop. Late replies belong to the original side
  conversation even if a different Session or pane is now active.
- If the destination draft changed Session, is sending, is editing a
  queued message or cannot save the quote, leave the answer available
  and explain the refusal. Never silently truncate a quote that exceeds
  the existing limit or redirect it into the currently focused Session.

## Acceptance

With a scripted provider, hold a first Turn open with a queued follow-up
and a nonempty draft. Ask about a passage, inspect the actual prompt,
stop a side answer, then complete another. Verify the main stream,
queue, draft and provider conversation stay intact. Return one quote,
remove it and compare the draft with the original. Check provider
attempt counts after duplicate Send, lost acknowledgement and restart.

Run a permitted command and edit a disposable file while the parent
works. Exercise simultaneous Requests and a denied operation under a
restricted parent. Check overlap accounting and Stop isolation. Switch
Sessions mid-answer, hide the panel with a draft, then return. Close the
tab, undo and check the draft and attempt count. Close again, let the
deadline expire and verify a fresh chat, retained file edit and no history
entry. Check late events and restart across the deadline. Compare the
assembled desktop states with the approved preview in light and dark,
including a narrow panel.
