# Dashboard

Status: draft

[GEN-356](https://linear.app/gencberke/issue/GEN-356) ·
[Layout](../design/surfaces.md#dashboard) ·
[D-90](../decisions.md#d-90-let-the-owner-schedule-recaps-and-address-one-session).
This is an owner-defined workflow. T3 Code at `469edb64a7`, `apps/web`,
has no equivalent cross-project recap and chat.

## Purpose

Open Dashboard from the sidebar to catch up, ask a question or send one
follow-up. Opening a Session returns to its normal controls. Reading the
overview does not mark every Session read.

## Behavior

- Cards show Projects with activity in the last seven days. The latest
  Session preview is available before generation. Refresh sends a batch of
  changed Projects or, when caught up, regenerates recent work. The same
  response supplies suggested questions. Starter questions are local.
- Choose a ready Codex or Claude model in Dashboard. General settings offers
  Off and the intervals in D-90. The proposed default is Off. Once due,
  automatic refresh runs only while Dashboard is visible and uncovered,
  for changed activity. Daily means 24 hours. Missed intervals never stack.
- Questions use recent Projects unless the question names a Project, in
  which case older work is eligible. Include up to eight Projects with the
  five latest listed, unarchived Session titles, states, timestamps and
  short previews per Project. Include up to four previous exchanges with
  that model. The conversation lasts through navigation until Clear chat
  or reload. Saved notes go with recaps and questions. Show the notes
  the model identifies as relevant. Keep notes, preferences and recap
  results locally per store across launches. Offer ten seconds to undo
  clearing the conversation or deleting a note.
- Sessions use the [sidebar states](activity-view.md). Unread completed
  work goes to To review, read completions to Done and active or background
  work to Working. Other states go to Needs you. Usage reads the existing
  [plan limits](usage-limits.md) and [history](usage-history.md). Estimated
  API cost uses list prices and can be incomplete.
- Choose one target with @ Session. Draft allows editing. Write and send
  authorizes one generated message immediately. Only the instruction goes
  into generation. The app fixes the destination and uses normal Session
  delivery or the [queue](queued-messages-draft.md) when busy or paused.

## Invariants

Generation has no Session tools or access to a Project folder. One request
can run at a time. A reply cannot pick a destination, invoke a slash command
or authorize another send. Stop suppresses delivery even if a reply races it.
A retry after a lost receipt reuses the original command ID, text and target.

## Failure modes

Save attempted revisions before automatic work. A failed request leaves the
last recap available. Refresh manually to retry unchanged work. Refuse new
work during shutdown, provider changes or storage failure. A missing target
prevents delivery. Keep an unconfirmed delivery locally until the user retries.

## Acceptance

With four active Projects, scroll to the fourth. Refresh once, add a note,
ask a suggested question, leave and return, then clear and check the note
survives. Check All and a state filter, switch usage metrics, select one
Session and verify exactly one follow-up. Choose an interval and verify that
unchanged work or an immediate reload after failure makes no repeat request.

## Open questions

The proposed visibility, seven-day window, context and retention limits above
await owner review with the assembled app. Keep them for the first version
to bound provider use and avoid forwarding full transcripts.
