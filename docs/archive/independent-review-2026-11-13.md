> Historical record, archived 2026-11-13. Original location: `docs/independent-review-2026-11-13.md`.
> The body preserves the assignment/observations from that time, including superseded
> statuses and original-context source/artifact paths. It grants no current execution,
> commit, messaging or model-call authority. Current successors and finding dispositions:
> [archive index](README.md), [current status](../status.md), [open work](../backlog.md).

# Independent review of packages 1a, 1b and Group 2 (2026-11-13)

Read-only review of `2c3ad75..eb28811`. Checks run: `pnpm test:engine` passed on
`eb28811`. Not rerun: `pnpm check`, the 49 native variants, live Codex. The UI
was judged from code and existing captures, not from a running window.

Verdict: the engine side is sound and no blocking correctness defect was found.
The connected UI is the weak side. The owner's visual review of the same build
rejected it (D-32); parity work is tracked in
`design/ui-implementation-checkpoint.md`.

Each finding names its track. Remove a row in the change that resolves it.
"Verified" means the reviewer read the code path; "reported" means a delegated
reviewer found it and the decisive lines were not re-read.

## UI behavior (UI track)

| Id | Finding | Evidence | Consequence |
| --- | --- | --- | --- |
| UI-1 | A resync during streaming applies buffered updates onto the stale selected detail. Verified; the lag itself was not observed and no test covers it. | `screens/engine-connection.ts:121-134`, `screens/session-detail-state.ts:86`; subscription capacity 256 in `crates/sphyrna-engine/src/lib.rs:26` | "Content arrived before its Item" error; the timeline stays stale until the Session is selected again. Breaks session-foundation invariants 2 and 6. Reset the detail before applying buffered updates. |
| UI-2 | Every accepted follow-up selects the Session again. Verified. | `screens/session-screen.tsx:218-220` | The timeline blanks and scroll position is lost on each message; a Session switch made while sending is undone. The spec asks for selection only after starting a Session. |
| UI-3 | While a Turn works the message box is read-only, not only unsendable. Verified. | `screens/session-screen.tsx:384-385,451` | The next message cannot be drafted while the agent works. |
| UI-4 | A resolved approval's receipt drops its subject. Verified. | `screens/request-mapping.ts:20-22` | History shows "Allow once" without the command or file that was approved. |
| UI-5 | The draft text is shared by all Sessions. Verified. | `screens/session-screen.tsx:63` | Text typed in one Session is sent to another after switching. |
| UI-6 | A Project header counts pinned Sessions that the group does not show. Verified. | `screens/session-sidebar.tsx:156,190` | "3" above two rows. Owner decides what the count means. |

## Visible gaps (UI track; parity items live in the checkpoint)

| Id | Finding | Evidence |
| --- | --- | --- |
| PAR-1 | The shell reserves a traffic-light inset and draws its own titlebar, but the window has no overlay titlebar configured. Appearance in the real window was not observed. | `components/app-shell/app-shell.tsx:83-85`, `src-tauri/tauri.conf.json:13-21` |
| PAR-2 | The open Session shows its title, Project and folder nowhere but the truncated sidebar row; a Session without a Project never shows its folder. | `screens/session-screen.tsx:481-526`, `screens/session-list-mapping.ts:4-24` |
| PAR-3 | Model names are raw ids in the Turn bar and Session row and labels in the composer. | `screens/timeline-mapping.ts:79`, `screens/session-list-mapping.ts:21` |
| PAR-4 | The screen builds product UI of its own: the version warning and its button, the "New session" button above a read-only composer, a disabled provider button, stacked plain notices. | `screens/session-screen.tsx:399-444,589-592,662-719` |

## Engine and specification (engine track)

| Id | Finding | Evidence | Consequence |
| --- | --- | --- | --- |
| ENG-2 | Start-up loads all history and every command receipt; every command, including rejected ones and selection, stores a receipt that is never automatically pruned. Verified. | `crates/sphyrna-engine/src/history_store.rs`, `lib.rs` (`dispatch`) | Start-up time and file size grow with use. Low; schedule before daily use. Owner chose paged loading (D-34); `specs/paged-history.md`, `paged-history-contract.md` and `paged-history-brief.md` are drafts. Finding stays open until implementation and measured evidence; no retention change is approved. |

ENG-1 was resolved in the owner-authorized hardening (D-33): inspect the executable
version on send, before accepting the message. Missing acknowledgement creates
no Session/Turn/Item, retains the draft and starts no provider work. Launch and
history selection stay provider-free. Spec and red/green acceptance evidence:
`specs/session-continuation.md` and `testing.md`, "1a/1b/Group 2 hardening evidence".

Checked and found correct: migration atomicity and rollback, per-entity writes,
continuation refusals, one runtime per Session, Project and Session operations,
and crash recovery of owned runtimes, which is fenced by boot session, the
application's own launchd label and kernel coalition
(`crates/sphyrna-codex/src/runtime_job.rs`).

## Tests and evidence (engine track)

| Id | Finding | Evidence |
| --- | --- | --- |
| TEST-6 | No test exercises a resync while a Session detail is open (UI-1). | — |

TEST-1–5 were addressed by the engine hardening: PJ1 checks stored and visible
rename before/after relaunch; T7 checks exact refusal, draft/history and traffic;
T2 observes present-provider launch/selection including version probes; N6 audits
all DML across product tables; T5 counts the fresh continuation runtime; LT2
requires the new host's successful kernel kill of a worker frozen before host
loss. Evidence and failed diagnostic attempts are in `testing.md`.
TEST-6 belongs to the separate Claude UI track.

The variant counts, live Turn counts and evidence directories cited in the
three package briefs exist and agree with the artifacts.
