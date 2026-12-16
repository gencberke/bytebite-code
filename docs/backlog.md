# Open work

Open work lives in Linear, not in this file:
[ByteBite Code project](https://linear.app/gencberke/project/sphyrna-e25be85fa014).
[Tracking](workflows/tracking.md) explains states and how to work an issue;
[status](status.md) says where things stand. An issue is a record, not permission
to start.

The list that used to be here is preserved as a
[snapshot](archive/backlog-2026-11-15.md). Its entries were moved on 2026-11-15.

## Old identifiers

Older documents and evidence records refer to work by codes. New work uses the
issue number and a plain description. Use this table to translate a code you
meet; do not use the codes for new work.

### Recovery steps, rounds and packages

| Code | What it meant | Now |
| --- | --- | --- |
| A0, A1 | Preserve the old worktrees and map their source | Done; [archive record](archive/README.md) |
| A2 | First history and message flow assembled in the real app | Done; [evidence](journeys.md#a2-first-assembled-native-history-and-message-flow) |
| A3 | Library trials: scroll library (rejected), Pierre diff cards, current Changes panel | Owner acceptance: [GEN-12](https://linear.app/gencberke/issue/GEN-12) |
| A4 | History foundation: reading position, large output, Retry, diff updates | Owner acceptance: [GEN-11](https://linear.app/gencberke/issue/GEN-11); code review: [GEN-13](https://linear.app/gencberke/issue/GEN-13) |
| A5 | One checkout; retire old worktrees | Done 2026-11-15 ([GEN-8](https://linear.app/gencberke/issue/GEN-8)); [record](archive/architecture-recovery-2026-11-15.md#one-checkout-and-worktree-disposition) |
| Stage A / Stage B | Foundation cleanup / the remaining M1 features | Milestones "Foundation cleanup" and "M1 — Daily use" |
| R0–R5 | Rounds of the earlier mock-first run | Historical; [archive](archive/mock-first-m1-run.md) |
| R6, R7 | Verified M1 candidate; owner acceptance and installable delivery | [GEN-29](https://linear.app/gencberke/issue/GEN-29), [GEN-28](https://linear.app/gencberke/issue/GEN-28) |
| E1–E6 | Engine foundation slices of the mock-first run | Historical; [evidence](journeys.md#r4-engine-foundations) |
| Packages 1a–8 | Original M1 package order | [Roadmap](roadmap.md#original-package-scopes); open parts are M1 issues |
| PH1–PH9, H1–H5 | Names of paged-history and history-store test cases | [Paged history spec](specs/paged-history.md), [native testing](testing-native.md) |

### Journeys

The ten journeys remain the product's connected user flows; their definitions
and research stay in the [journey record](journeys.md#journey-stages).

| Code | Journey | Open work |
| --- | --- | --- |
| J01 | Launch and providers | [GEN-14](https://linear.app/gencberke/issue/GEN-14), [GEN-15](https://linear.app/gencberke/issue/GEN-15), [GEN-16](https://linear.app/gencberke/issue/GEN-16), [GEN-17](https://linear.app/gencberke/issue/GEN-17) |
| J02 | Projects and Sessions | [GEN-18](https://linear.app/gencberke/issue/GEN-18); moving a Session into a Project is deferred: [GEN-43](https://linear.app/gencberke/issue/GEN-43) |
| J03 | Conversation and work | [GEN-22](https://linear.app/gencberke/issue/GEN-22) |
| J04 | Control ongoing work | [GEN-19](https://linear.app/gencberke/issue/GEN-19) |
| J05 | Approvals and questions | [GEN-20](https://linear.app/gencberke/issue/GEN-20), [GEN-21](https://linear.app/gencberke/issue/GEN-21) |
| J06 | History and recovery | [GEN-11](https://linear.app/gencberke/issue/GEN-11) |
| J07 | Attachments and editor links | [GEN-23](https://linear.app/gencberke/issue/GEN-23), [GEN-24](https://linear.app/gencberke/issue/GEN-24) |
| J08 | Git and changes | [GEN-12](https://linear.app/gencberke/issue/GEN-12) |
| J09 | Exact Revert | Deferred: [GEN-42](https://linear.app/gencberke/issue/GEN-42) |
| J10 | Settings and shell | [GEN-25](https://linear.app/gencberke/issue/GEN-25), [GEN-26](https://linear.app/gencberke/issue/GEN-26), [GEN-27](https://linear.app/gencberke/issue/GEN-27) |

### Former backlog entries

| Old ID | What it was | Issue |
| --- | --- | --- |
| UI-1, TEST-6, ENG-2 | Paged history foundation: resync while streaming, reading positions and the PH1–PH9 native cases | [GEN-11](https://linear.app/gencberke/issue/GEN-11) |
| UI-2, UI-4, UI-5, PAR-3 | A follow-up keeps the reading position; approval receipts keep their subject; drafts stay per Session; readable model labels | [GEN-33](https://linear.app/gencberke/issue/GEN-33) |
| UI-3, UI-6, PAR-4, UI-PARITY | Drafting while the agent works; the removed Project count; notices and actions as composites; the first UI parity pass | [GEN-30](https://linear.app/gencberke/issue/GEN-30) |
| PAR-1 | Native window chrome against the design | [GEN-32](https://linear.app/gencberke/issue/GEN-32) |
| PAR-2 | Starting a projectless Session in an app-managed workspace, without a folder picker | [GEN-18](https://linear.app/gencberke/issue/GEN-18) |
| PAR-2-MOVE | Moving a Session into a new or existing Project (deferred, D-41) | [GEN-43](https://linear.app/gencberke/issue/GEN-43) |
| SETUP-AUTO | Automatic provider checks at startup and on relevant settings changes (D-39) | [GEN-17](https://linear.app/gencberke/issue/GEN-17) |
| ENG-PLATFORM | Codex runtime ownership is macOS-only and uses private process interfaces | [GEN-37](https://linear.app/gencberke/issue/GEN-37) |
| TEST-COLD, TEST-LATE | A durable-uncertainty engine test that failed once after a clean build; a late-output check without a settle window | [GEN-36](https://linear.app/gencberke/issue/GEN-36) |
| TEST-PRODUCTION | Runtime coverage of the ordinary binary: default store, GUI-launch executable discovery, Cmd-Q and window close | [GEN-28](https://linear.app/gencberke/issue/GEN-28) |
| INVESTIGATIONS | The queued Claude protocol and installable app investigations | [GEN-14](https://linear.app/gencberke/issue/GEN-14) (Claude), [GEN-28](https://linear.app/gencberke/issue/GEN-28) (packaging) |
| U-01 | Syntax highlighting in code blocks and tool output | [GEN-38](https://linear.app/gencberke/issue/GEN-38) |
| U-02 | File links open the chosen editor | [GEN-24](https://linear.app/gencberke/issue/GEN-24) |
| U-03, U-04 | Physical hover and keyboard focus; broader native WebKit rendering | [GEN-31](https://linear.app/gencberke/issue/GEN-31) |
| U-05, REF-CAPTURES | Broader formatting of untouched composites; the partial Orca reference captures | [GEN-51](https://linear.app/gencberke/issue/GEN-51) |
| U-06, U-25, U-26 | App motion setting; native transparency and material; color-theme setting and accent choice | [GEN-47](https://linear.app/gencberke/issue/GEN-47) |
| U-07 | Composer file mentions | [GEN-48](https://linear.app/gencberke/issue/GEN-48) |
| U-08 | Composer drop overlay, pasted-text pill and intake notices | [GEN-23](https://linear.app/gencberke/issue/GEN-23) |
| U-09, U-11 | Queue editing, reordering and pause, steering and message recall; the shared runtime mode set | [GEN-19](https://linear.app/gencberke/issue/GEN-19) |
| U-10, U-18 | Narrow composer toolbar behavior; right panel width persistence | [GEN-39](https://linear.app/gencberke/issue/GEN-39) |
| U-12 | Session search and find within a Session | [GEN-49](https://linear.app/gencberke/issue/GEN-49) |
| U-13 | Status resource usage and Keep awake | [GEN-44](https://linear.app/gencberke/issue/GEN-44) |
| U-14 | Sidebar width persistence and native window drag | [GEN-32](https://linear.app/gencberke/issue/GEN-32) (window drag), [GEN-39](https://linear.app/gencberke/issue/GEN-39) (width) |
| U-15 | Diff line comments | [GEN-50](https://linear.app/gencberke/issue/GEN-50) |
| U-16 | Exact Revert (deferred, D-41) | [GEN-42](https://linear.app/gencberke/issue/GEN-42) |
| U-17, U-27 | Very large diff presentation; multi-MiB output rendering cost | [GEN-35](https://linear.app/gencberke/issue/GEN-35) |
| U-19 | Request to leave plan mode | [GEN-20](https://linear.app/gencberke/issue/GEN-20) |
| U-20 | Provider instance settings | [GEN-16](https://linear.app/gencberke/issue/GEN-16) |
| U-21 | Automatic archiving settings | [GEN-45](https://linear.app/gencberke/issue/GEN-45) |
| U-22 | Native notification permission | [GEN-41](https://linear.app/gencberke/issue/GEN-41) |
| U-23 | Remaining keyboard shortcuts | [GEN-40](https://linear.app/gencberke/issue/GEN-40) |
| U-24 | ByteBite Code commands in the slash menu | [GEN-46](https://linear.app/gencberke/issue/GEN-46) |

### Provisional choices

The original alternatives are in the
[archived register](archive/mock-first-m1-run.md#provisional-choices-awaiting-the-owner).

| Old ID | What it was | Issue |
| --- | --- | --- |
| PC-01 | Product checkpoint `0b2c1e7` as the provisional visual baseline | [GEN-30](https://linear.app/gencberke/issue/GEN-30) |
| PC-02, PC-14 | Cancelling a question closes its Request while Stop interrupts the Turn; a Codex question closure does not confirm the answer | [GEN-20](https://linear.app/gencberke/issue/GEN-20) |
| PC-03, PC-04 | Move-conflict choices (keep the Project file or use the Session file); refusing to move a Session whose root another Session uses | [GEN-43](https://linear.app/gencberke/issue/GEN-43) |
| PC-05 | Permission choices Read only, Workspace write and Full access, applied to future Turns | [GEN-19](https://linear.app/gencberke/issue/GEN-19) |
| PC-06 to PC-08 | Provider instance identity and edit rules; acknowledging untested Claude versions per app run; keeping a labelled last-known model catalog after a failed refresh | [GEN-16](https://linear.app/gencberke/issue/GEN-16) |
| PC-09 | Keep running when the window closes defaults to off | [GEN-76](https://linear.app/gencberke/issue/GEN-76) |
| PC-10 | General and Session view settings autosave | [GEN-25](https://linear.app/gencberke/issue/GEN-25) |
| PC-11 | Editor choices System, VS Code and Cursor, System by default | [GEN-24](https://linear.app/gencberke/issue/GEN-24) |
| PC-12 | Open local error log shows a read-only in-app viewer | [GEN-25](https://linear.app/gencberke/issue/GEN-25), [GEN-27](https://linear.app/gencberke/issue/GEN-27) |
| PC-13 | A preparing or failed attachment blocks sending | [GEN-23](https://linear.app/gencberke/issue/GEN-23) |

Decision numbers (`D-nn`, [decisions](decisions.md)) and capability rows
(`O1`, `P7`, `CL11`…, [inventory](reference/t3code-inventory.md)) are still current
reference identifiers.
