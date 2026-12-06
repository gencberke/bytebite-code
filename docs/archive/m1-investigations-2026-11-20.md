# M1 investigations

> Archived 2026-11-20. Historical record, not a current plan or authority. The Claude investigation finished as [GEN-14](https://linear.app/gencberke/issue/GEN-14); packaging is [GEN-28](https://linear.app/gencberke/issue/GEN-28) and the [M1 closeout plan](m1-closeout-2026-12-07.md).

Status: queued (2026-11-13); not dispatched. This is retained scope for a future request, not current execution or model-call authority.

Two bounded investigations from the [roadmap](../roadmap.md). Each ends in a findings file and a list of owner
decisions. Neither changes product code, installs anything, signs in, or edits
user or system configuration. Both can run independently of the completed foundation packages,
once explicitly assigned, in one or several sessions that touch only the named files.

Prepared 2026-11-13, not dispatched.

## Implementation review

- **State:** not applicable — document-only investigations, no product implementation.
- **Last review:** none for implementation.
- **Open findings:** not applicable to implementation; investigation questions remain below.

## A. Claude Code protocol

**Why.** Claude Code is required in the first release (D-9) and its integration
path is unknown. The accepted provider boundary has Codex implementation evidence; Claude's
protocol still needs direct investigation before Group 3. D-1 names the trigger to watch: driving a harness
from Rust must not mean rebuilding large parts of an official SDK.

**Start from.** [t3code-inventory.md](../reference/t3code-inventory.md) (row P8, "Harness protocols" and
"Rust libraries", including its "Could not verify" list),
[codex-first-provider-findings.md](../reference/codex-first-provider-findings.md) as the model for the output,
`crates/sphyrna-provider/src/` for the current boundary, and
[session-continuation.md](../specs/session-continuation.md) for what a provider must support.

**Establish, each with its source and whether it was observed or only read:**

1. Which ways exist to drive Claude Code from another program without the
   TypeScript SDK, and which of them Anthropic documents as supported. For each:
   transport, framing, and whether it needs a Node runtime.
2. On the candidate path: starting a conversation with a chosen folder and
   model, streamed assistant text and tool activity, and the terminal signal.
3. Approvals: how a permission request reaches the client, how it is answered,
   which scopes exist, and how the fixed permission modes map (D-7).
4. Interrupting a running turn, and what the client sees.
5. The conversation handle, resuming it in a new process, and what happens when
   it is missing. Rolling history back, forking and steering: present or absent.
6. Passive checks: detecting installation, version and sign-in without starting
   a conversation, hooks or MCP servers (P4).
7. Model and option discovery (P3), reported token usage (P15), questions to the
   user (O7).
8. How descendant processes are owned and whether the existing macOS ownership
   mechanism applies unchanged.

If a future dispatch authorizes live observation, use only a Claude Code installation and sign-in
that already exist, in disposable folders, and with at most four model turns.
If none is installed, the findings stay documentation-based and say so.

**Output.** `reference/claude-provider-findings.md`; a recommendation of one
path with its cost and risks; a table of the provider boundary's operations
against Codex and Claude, marking what differs; open decisions for the owner.
Update the Claude open question in [architecture.md](../architecture.md) and inventory row P8's note. No
decision entry is written without the owner.

## B. Installable application

**Why.** The app runs only through `pnpm dev`; `bundle.active` is false. Daily
use, a few friends, and the open physical hover and keyboard verification all
need a real `.app`. Earlier evidence already shows two obstacles: a rebuilt
launcher started from a protected folder waits on a macOS consent prompt
([first-codex-brief.md](../archive/first-codex-brief.md), "Discovery overlap revision"), and an app started from
the Dock does not inherit the shell's PATH (X19).

**Start from.** `apps/desktop/src-tauri/tauri.conf.json`,
`scripts/native-build.mjs`, [README.md](../../crates/sphyrna-codex/README.md) (launcher and
ownership), `crates/sphyrna-codex/src/runtime_job.rs` (where the launcher is
looked up), [native process staging](../testing-native.md#macos-generated-process-staging), and Tauri's
current bundling documentation.

**Establish:**

1. What a bundle needs so the host finds the runtime launcher: where the helper
   sits inside the `.app` and how it gets there in the build.
2. Code identity: what ad-hoc signing gives and what it does not on this macOS
   version, what a stable identity would need, and what changes for a friend's
   machine (quarantine, first launch). Report cost and what the owner would have
   to obtain; do not obtain it.
3. Protected folders: which process macOS holds responsible when the launchd-started
   helper opens a workspace under Documents, when the prompt appears, and whether
   a stable identity makes consent persist across rebuilds.
4. Environment: what a Dock-launched app has in PATH and how Codex and the tools
   it runs would find the user's toolchains; options and their risks.
5. Store location and identity: the application data directory of the bundled
   app, and how a development build and an installed build avoid sharing one
   store.
6. Whether the bundled app is reachable by the accessibility and computer-use
   tooling that the bare executable was not ([ui-focus-brief.md](../archive/ui-focus-brief.md)).

If a separate dispatch authorizes it, build/launch only an unsigned or ad-hoc
disposable bundle in an ignored directory. Changing signing settings, keychains, privacy permissions or
anything outside the repository is not.

**Output.** `reference/packaging-findings.md` with the observations, a proposed
build command and bundle layout, the list of what the owner must decide or
obtain, and a proposed bounded implementation package once the owner chooses its path.

Current prerequisites: [roadmap](../roadmap.md), [status](../status.md), and [engine reuse findings](../reference/engine-reuse-findings.md). Proposed future outputs named above do not exist yet.
