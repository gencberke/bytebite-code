# Question Requests

Status: agreed

## Purpose

Present a live question to the user and route its answer or Stop to the originating provider request.

This contract covers live Codex questions and [Claude Code](claude-code.md)
`AskUserQuestion`. For ACP forms see [Antigravity](antigravity.md) and [OpenCode](opencode.md). The real app offers Answer and Stop. The owner approved
keeping the separate Cancel action in the design preview. Scripted native
coverage includes host loss, and installed-provider checks exercise answer
delivery on both adapters. [GEN-20](https://linear.app/gencberke/issue/GEN-20)
records the connected card and native evidence. The Answer and Stop choices
follow the owner's [M1 decision](../archive/m1-closeout-2026-12-07.md#decisions-of-2026-11-20).

Sources: [J05 Request research](../reference/journey-j05-requests-findings.md)
and the [Codex spec](codex.md). Upstream reference: T3 Code at
`bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`.
Cancellation and mode transitions were read in
`apps/server/src/orchestration-v2/Orchestrator.ts`,
`apps/server/src/orchestration-v2/Adapters/CodexAdapterV2.ts`,
`apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts`, and
`packages/effect-codex-app-server/src/protocol.ts`.

A provider question Request has an app-owned Request ID and opaque provider
reference. It contains one or more questions, each with an opaque ID, optional
header, prompt, options with opaque IDs and optional descriptions, and flags
for multi-select, free text, and optionality. The answer records the question
ID, selected option IDs and text. IDs are compared, not interpreted. The engine
rejects unknown or duplicate IDs, invalid options, missing required answers,
unsupported text, and excess choices for a single-select question. Optional
questions may be omitted or answered empty. Malformed questions fail the Turn.
Secret input and other provider-specific types are outside the scope of this spec.

## Answerability and settlement

Codex and Claude Code emit live question Requests that wait for an answer. T3 Code permits
dismissal only for a question answered by a separate message. For a live
question it offers Answer or Stop. Codex can also ask without blocking its Turn.
A structured async question on a live Default Turn uses the same card.
The provider can keep working. A terminal Turn closes the live answer
path and never starts another Turn automatically.

For a request with several questions, the timeline identifies the group by
its question count and the child name when present. The tray identifies the
current question. A single question still shows its prompt in the timeline.

An answer requires a pending question on the current working Turn and a
matching live runtime. The renderer can read the current Turn and runtime from
`SessionControl`. A question in `pendingRequests` is answerable while its Turn
is working, the runtime is present, and its answer and submission fields are
empty. Once an answer is accepted, the card is submitting until it settles.
A Request with several questions shows one question at a time, with a chip per
question to move between them. Submit on the last question sends only when every
required question has an answer; otherwise it moves to the first required
question still unanswered (GEN-285). T3 Code disables Submit instead; moving
there keeps the way to the missing answer one key away.
Stop interrupts the Turn and cancels all of its pending Requests. Neither
current adapter offers standalone dismissal for a live question.

Approval commands and question commands validate their own Request types.
Acceptance records the proposed answer and delivers a typed control correlated
by native reference. Separate events record submission and confirmed resolution.
For a question, `itemId` records the preceding parent Item at arrival. The
settled receipt follows that Item in the Turn's foldable work, preserving
Request order when several share a position. Older unanchored receipts lead
the work. Pending questions remain actionable at the composer.

Duplicate command IDs return the same receipt. Competing answers and unsolicited
or uncorrelated confirmations are refused. When an answer's dispatch fails without
a receipt, the card shows the original answers with editing locked. **Retry original
answer** repeats that command and its answers under the same ID, including after
switching Sessions and back. The question chips still let the user review all answers.
A definite refusal restores editing on a still-pending Request. A click while an
answer is in flight sends nothing new (GEN-285).

A closed response path immediately removes the question from live controls and
keeps the terminal receipt. A withdrawal records cancellation. A closure
without a confirmed answer records expiry. Cancellation and expiry preserve any
accepted answer. An expired receipt with a recorded provider write says
“Answer sent · Delivery unconfirmed”. The send describes the observable write
and does not confirm that the model received the answer. Stop revokes the Turn's available response and steer
permits before recording Stop. The provider adapter atomically claims a response
permit before encoding and writing the reply. If Stop revokes the permit first,
the adapter sends nothing. If the adapter claims it first, it can still write
the reply after Stop. Canceling the Request marks delivery of its accepted
answer uncertain. Restart expires a question whose live response path was lost.
Late answers and notifications leave the settled receipt unchanged, and
uncertain answers are never automatically retried.

The current storage seam adds question data to the existing approval-shaped
Request record. A later shared Request union may be preferable when provider
capability and UI mappings are integrated; that representation decision and
real-provider behavior need separate evidence and owner review.

## Codex async message questions

In Default mode a completed root agent message with `delivery: "async"`
and valid `questions` (titles and optional string choices) opens one Request
for that Item. Offer free text on every question. Suppress the companion
rendered text and repeated delivery, including terminal replay. Ordinary
prose stays prose. Full access affects permissions only.

Submit sends the prompts and answers once through `turn/steer` with the
original thread and expected Turn, under a live answer permit. Only a matching
acknowledgement resolves it. On rejection, timeout, Stop or Turn end there is
no automatic retry or follow-up. The blocking RPC path below stays separate.

## Provisional Codex adapter subset

The R5 adapter targets the observed Codex 0.167.0 experimental blocking RPC.
The shared real source/UI is connected and the assembled scripted-native subset
is verified on the [journey record](../journeys.md#r5-j05-blocking-question-subset). Working
runtime initialization opts into the experimental API; passive inspection stays
nonexperimental. The Codex descriptor now advertises `questions` as true.
Advertisement is availability for the ordinary configured app, not a dispatch
fence: actual correlated supported Requests can be answered by the conditional
handler. ByteBite enables `features.default_mode_request_user_input` on its
Codex thread start and resume requests. Codex can then ask an optional
clarification in Default mode with the same live RPC as Plan. It labels the
Default-mode request `isBlocking: false` although its tool waits for a reply.
Codex's own Default-mode instructions determine when the tool is appropriate.

The adapter requires the current native thread and a Turn whose start response
confirmed `inProgress`, a nonempty item ID, a boolean blocking flag and nonempty
choices with distinct labels and string descriptions. Unknown fields in the
request parameters, questions and options are ignored. `isSecret` and `isOther`
default to false when absent, matching the installed version's
[protocol defaults](https://github.com/openai/codex/blob/rust-v0.167.0/codex-rs/app-server-protocol/src/protocol/v2/item.rs).
Automatic resolution, missing or malformed identities or required fields, secret
input, malformed flags, null or empty choices, duplicate IDs or labels and
other unverifiable blocking forms fail the Turn.
A supported question is shown with either blocking flag and uses the same live
response path. An unsupported, correlated nonblocking form receives an RPC
error and a notice while the Turn continues. Diagnostic tracing omits payloads with secret input
or a malformed secret flag. The adapter preserves string versus
integer RPC IDs, native thread/Turn/item/question identities, and
maps app option IDs to the exact supplied labels; Other sends the exact entered
string. Every question requires exactly one offered choice or allowed nonblank
Other answer. Multiple selections, unanswered fields, and carrying a question
past the end of the Turn are outside this live response path. Native RPC ID
reuse involving a question in one Turn is refused:
the resolution event lacks item and Turn IDs, so a late duplicate cannot be
safely distinguished from resolution of the reused ID.

A response is written at most once and requires a live permit. Codex's correlated
`serverRequest/resolved` notification retires the path immediately. It carries
no answer outcome, even if received after the response write. The Request
becomes expired and any accepted answer remains inspectable. The internal
raw-item stream can carry a recorded answer on newly started threads but
cannot be enabled on an ordinary resume in Codex 0.172.0. ByteBite uses the same
receipt on new and resumed threads. When Stop settles the Request first, the
receipt stays cancelled. This preserves the R5-J05-R1 confirmation boundary
(PC-14).

The opaque provider reference carries native thread/Turn/item/RPC identities,
while the normalized Question event has no separate native item field. An
independently queryable item association would require a contract change.

## Claude questions and Plan proposals

Claude's `AskUserQuestion` uses the live `can_use_tool` callback. A matching tool
result confirms a submitted response. An explicit `control_cancel_request`
withdraws the callback and cancels the Request, including when a response has
already been written. A written response in that case is recorded as uncertain.

Claude's `ExitPlanMode` preserves the proposed plan as a completed Plan item.
The adapter denies the provider's attempted mode transition. The user chooses
the mode for their next message, separately from answering provider questions.

## Acceptance

Answer a live question, then exercise Stop and host loss with a question open. Verify correlation and that a lost callback cannot be answered as a new request.
