# Question Requests — draft

Status: draft, implemented provisionally in the engine and shared UI. A bounded
Codex blocking subset is connected and scripted-native verified; the full
question contract, installed-provider app fidelity and owner acceptance remain
open. The [Claude Code](claude-code.md) adapter maps `AskUserQuestion` to a
Question; its native case (CL3) runs only in the live Claude acceptance.

Sources: J05 Request research and the existing [Codex spec](codex.md). The
research read T3 Code at `bbdc7dca320ee4fbc7131498aaffef2fa1eb3d41`; it did
not run the reference app.

A provider question Request has an app-owned Request ID and opaque provider
reference. It contains one or more questions, each with an opaque ID, optional
header, prompt, options with opaque IDs and optional descriptions, and flags
for multi-select, free text, and optionality. The answer records the question
ID, selected option IDs and text. IDs are compared, not interpreted. The engine
rejects unknown or duplicate IDs, invalid options, missing required answers,
unsupported text, and excess choices for a single-select question. Optional
questions may be omitted or answered empty. Malformed questions fail the Turn.
Secret input and other provider-specific types are not represented by this draft.

Only a pending question on the current working Turn with a live response path
can be answered. Approval commands cannot answer questions, and question commands
cannot answer approvals. Acceptance records a proposed answer and delivers a
typed provider control correlated by native reference; it is not a provider
confirmation. Distinct events record submission and resolution. Duplicate command
IDs return the same receipt; another answer is rejected once submission begins.
An unsolicited submission or unknown correlation cannot confirm a Request.

Stop cancels pending Requests and revokes their response permits. If an answer
was already accepted, its delivery is uncertain and is never automatically
retried; transport I/O already in progress cannot be recalled. Restart expires
Requests whose live response path was lost. Later answers and stale resolutions
cannot reopen a cancelled or expired Request.

The current storage seam adds question data to the existing approval-shaped
Request record. A later shared Request union may be preferable when provider
capability and UI mappings are integrated; that representation decision and
real-provider behavior need separate evidence and owner review.

## Provisional Codex adapter subset

The R5 adapter targets the observed Codex 0.167.0 experimental blocking RPC.
The shared real source/UI is connected and the assembled scripted-native subset
is verified on the [journey record](../journeys.md#r5-j05-blocking-question-subset). Working
runtime initialization opts into the experimental API; passive inspection stays
nonexperimental. The Codex descriptor now advertises `questions` as true.
Advertisement is availability for the ordinary configured app, not a dispatch
fence: actual correlated supported
Requests can be answered by the conditional handler. The one live protocol
probe covered two required non-secret single-choice questions in a Plan-mode
Turn, including one exact offered label and one explicit Other string. It did
not exercise the app; no Plan-mode or default-mode feature setting is changed
by this slice.

The adapter requires the current native thread and a Turn whose start response
confirmed `inProgress`, a nonempty item ID, explicit blocking and non-secret
flags, nonempty choices with distinct labels,
and an explicit Other flag. It refuses unknown fields, automatic resolution,
missing or malformed identities/fields, secret, null/empty choices, duplicate
IDs or labels and other unverifiable blocking forms; these fail the Turn.
A correlated nonblocking request is refused with an RPC error, records a notice
and leaves the Turn running. Diagnostic tracing omits payloads marked secret or
without a verifiable non-secret flag. The adapter preserves string versus
integer RPC IDs, native thread/Turn/item/question identities, and
maps app option IDs to the exact supplied labels; Other sends the exact entered
string. Every question requires exactly one offered choice or allowed nonblank
Other answer. Multiple selections and optional or asynchronous questions are
not supported. Native RPC ID reuse involving a question in one Turn is refused:
the resolution event lacks item and Turn IDs, so a late duplicate cannot be
safely distinguished from resolution of the reused ID.

A response is written at most once and only for a live permitted response
path. A native closure handled before local submission retires that path and
expires the Request. The closure notification has no answer outcome: it may
have been sent before our response even when handled afterwards. Normal Turn
completion and successful cleanup cannot establish the missing causal link.
The provisional adapter therefore never treats that closure as confirmation of
our answer. At terminal settlement the accepted answer remains inspectable in
an expired, delivery-uncertain receipt, even if the Turn completed. Stop instead
marks it cancelled and uncertain. No automatic retry is sent. This conservative
boundary addresses R5-J05-R1; individual answer confirmation needs new wire
proof, rather than a more optimistic timing assumption (PC-14).

The opaque provider reference carries native thread/Turn/item/RPC identities,
while the normalized Question event has no separate native item field. An
independently queryable item association would require a contract change.
