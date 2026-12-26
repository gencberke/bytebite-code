# Dashboard

Status: agreed

[GEN-356](https://linear.app/gencberke/issue/GEN-356) ·
[Layout](../design/surfaces.md#dashboard) ·
[D-90](../decisions.md#d-90-let-the-owner-schedule-recaps-and-address-one-session).
[D-94](../decisions.md#d-94-use-two-chat-first-dashboard-layouts) settles
the layouts, and the owner accepted [GEN-356](https://linear.app/gencberke/issue/GEN-356)
on 2026-12-26.
This is an owner-defined workflow. T3 Code at `469edb64a7`, `apps/web`,
has no equivalent cross-project recap and chat.

## Purpose

Open Dashboard from the sidebar, Search and actions or Cmd/Ctrl+D to catch up,
ask a question or send one follow-up. Opening a Session returns to its normal controls. Reading the
overview does not mark every Session read.

## Behavior

- Overview lists Projects with activity in the last seven days. The latest
  Session preview is available before generation. Refresh sends a batch of
  changed Projects or, when caught up, regenerates recent work. The same
  response supplies suggested questions. Ask for two to four sentences per
  Project where evidence allows, covering concrete changes and results,
  then any blockers, decisions or supported next steps. Existing recaps
  remain until refreshed. Starter questions are local.
- Settings → Dashboard offers two [layouts](../decisions.md#d-94-use-two-chat-first-dashboard-layouts).
  Overview shows recent Projects on the right by default. Reading & chat
  shows one Project's full recap on the left. Both show Sessions underneath
  and Usage at the foot. Each section scrolls independently. Drag the inner
  edge or use its arrow keys to resize. The window remembers each width
  separately and temporarily limits it to keep chat usable. A saved Balanced
  or Priorities choice opens Overview.
- Before asking, Overview shows Recent work. For a stale or missing recap
  show the latest Session preview. The full reader identifies an older recap.
  Each Project links to its first Needs you Session, then To review if none
  needs input, otherwise its latest Session. Reading & chat instead shows the
  selected Project's five latest Sessions with previews. Browsing these views
  does not request generation or mark Sessions read.
- In Overview, selecting a Project opens its recap in the conversation.
  Selecting another before asking replaces that recap. Once a question
  follows it, the recap stays in the transcript. Selecting the Project again
  or removing its chip returns to cross-project questions. Before the first
  answer, Overview replaces Clear chat and returns without losing the question.
- Remember the layout and whether Usage is folded per store. Remember the
  selected Project only for Reading & chat. Switching layouts preserves the
  question, notes editor, target, draft and chat without generating a reply.
- A question stays visible while it is answered and after a failure. When an
  answer concerns one Project, the reply links to its latest Session.
- Settings → Dashboard and Dashboard share the model and effort.
  Choose a ready Codex, Claude or Antigravity (agy 1.6.2+) model. Changing
  the model clears saved recaps. Settings → Dashboard offers automatic
  recap at the intervals in D-90. It defaults to Off. Once due,
  automatic refresh runs only while Dashboard is visible and uncovered,
  for changed activity. Daily means 24 hours. Missed intervals never stack.
- Questions use recent Projects unless the question names a Project, in
  which case older work is eligible. A selected Project and its recap are
  the default subject, and preset questions refer to it. If it leaves the
  seven-day window, Reading & chat shows the most recent Project and
  Overview returns to cross-project questions.
  Include up to eight Projects with the five latest listed, unarchived Session titles, states, timestamps and
  short previews per Project. A fresh request includes excerpts from up to
  four previous exchanges for Codex and Claude. An unchanged Antigravity chat
  continues until Clear chat or reload. To restart it safely, include the
  newest confirmed exchanges with that model that fit the 96 Ki UTF-16
  input budget. Limit each excerpt to 800 question and 1,200 answer units.
  The conversation lasts through navigation until Clear chat or reload.
  Clear chat drops the conversation history, opened recaps and unsent
  question. Overview returns to all Projects. Reading & chat keeps the
  selected Project. Undo restores the exchanges and opened recaps, but
  does not restore unsent question text. Saved notes go with recaps and questions. Show the notes
  the model identifies as relevant. Keep notes, preferences and recap
  results locally per store across launches. Offer ten seconds to undo
  clearing the conversation or deleting a note.
- Sessions use the [sidebar states](activity-view.md). Unread completed
  work goes to To review, read completions to Done and active or background
  work to Working. Other states go to Needs you. All shows Waiting for you
  first (Needs you, then To review), followed by Working and Done together
  in order of latest activity. Each Session occurs once. The filter can
  select any one state group. Local search matches Project names, Session
  titles and previews within the chosen filter. Escape closes search.
  Usage reads the existing
  [plan limits](usage-limits.md) and [history](usage-history.md). Estimated
  API cost uses list prices and identified provider amounts and can be incomplete. The chart divides each
  day by provider for the selected metric. The legend gives shares of the
  seven-day total. Unpriced usage contributes tokens and no estimated cost.
- Choose one target with @ Session. Draft allows editing. Write and send
  authorizes one generated message immediately. Only the instruction goes
  into generation. The app fixes the destination and uses normal Session
  delivery or the [queue](queued-messages-draft.md) when busy or paused.

## Invariants

Generation has no Session tools or access to a Project folder. One request
can run at a time. A reply cannot pick a destination, invoke a slash command
or authorize another send. Stop suppresses delivery even if a reply races it.
A retry after a lost receipt reuses the original command ID, text and target.

## Antigravity follow-ups

The [headless CLI](https://antigravity.google/docs/cli/headless/) receives
one JSON user event through stdin in a private workspace. Use strict
[tool permissions](https://antigravity.google/docs/permissions/?tab=cli)
with explicit denials for files, shell commands, URLs and MCP. The engine
keeps the CLI conversation ID in memory. Only the previous confirmed question
can supply it. Send just the new question on a match. A new context, changed
selection or provider check, canceled or uncertain request requires a fresh
prompt. Never automatically resend a failed request. Recap and draft requests
stay separate. Clear and reload break the link to earlier answers. They do
not delete provider-owned history. Cache hits depend on the provider.

## Failure modes

Save attempted revisions before automatic work. A failed request leaves the
last recap available. Refresh manually to retry unchanged work. Refuse new
work during shutdown, provider changes or storage failure. A missing target
prevents delivery. Keep an unconfirmed delivery locally until the user retries.

## Acceptance

With four active Projects, scroll to the fourth. Refresh once, add a note,
ask a suggested question, leave and return, then clear and check the note
survives. Check All and a state filter, compare daily provider shares for
both metrics, change layout and effort in Settings and verify that Dashboard
reflects them without starting any generation. Open a recap in the
conversation, replace it and remove it. Fold and unfold Usage. Switch between
the two layouts with a draft and a note in progress. Verify that both and the
conversation survive. Select one
Session and verify exactly one follow-up. Choose an interval and verify that
unchanged work or an immediate reload after failure makes no repeat request.

## Open questions

The proposed visibility, seven-day window, context and retention limits above
await owner review with the assembled app. Keep them for the first version
to bound provider use and avoid forwarding full transcripts.
