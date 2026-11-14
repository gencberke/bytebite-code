# Question Requests — draft

Status: draft normalized contract and engine behavior for M1 mock coverage.
Owner-specific presentation and provider capabilities remain open. The fake peer
implements this contract; this does not establish Codex or Claude support.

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
cannot reopen a cancelled or expired Request. The existing Codex adapter rejects
the typed question-response control rather than claiming question support.

The current storage seam adds question data to the existing approval-shaped
Request record. A later shared Request union may be preferable when provider
capability and UI mappings are integrated; that representation decision and
real-provider behavior need separate evidence and owner review.
