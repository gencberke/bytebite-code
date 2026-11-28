# Workspace Changes read boundary

Status: queued

Keep the Changes panel bound to the selected Session. Each refresh stays
read-only and each row displays and copies its own patch. Steps 1–3 below
preserve the delivery and review record. [GEN-99](https://linear.app/gencberke/issue/GEN-99)
groups the remaining work on partial results and Git compatibility.
The starting point was the GEN-13 review of main `7196ca5` and the
[workspace Changes contract](../specs/workspace-changes.md).

## Order and ownership

1. [GEN-93](https://linear.app/gencberke/issue/GEN-93) owns the Git subprocess
   boundary. Resolve how to isolate effective configuration from each working
   tree reader. Evaluate an isolated read-only Git context before changing
   dependencies or reducing supported workspace types. A later scan cannot
   enforce the policy of a process that already started. The implementer owns
   the Changes calls in `git_read.rs` and `working_changes.rs` and their
   focused Git tests. Keep checkpoint capture and publication untouched.
2. [GEN-95](https://linear.app/gencberke/issue/GEN-95) owns opening the saved
   Session directory and discovered repository root. Reject redirected or
   invalid paths before worktree reads, using directory-only descriptors.
   Keep the final binding checks and preserve valid generic query callers.
   Own the Changes entry point in the checkpoint crate, the engine wrapper
   when needed, and focused regression tests.
3. [GEN-96](https://linear.app/gencberke/issue/GEN-96) owns per-row parsing and
   copy. Match the exact path and layer when pathspecs include descendants.
   Pin parser-compatible headers and retain each patch section for that path,
   including tracked regular-file and symlink transitions. Own the per-row
   patch assembly and tests, with the Pierre component and its affected case
   when needed. Sequence writes to `working_changes.rs` with GEN-93 and GEN-95.
4. [GEN-99](https://linear.app/gencberke/issue/GEN-99) is a lower-priority
   follow-up. Preserve complete status records up to the configured bound and
   distinguish truncation from a failed or changed read.
5. [GEN-110](https://linear.app/gencberke/issue/GEN-110) covers compatibility
   under the same package. Settle the minimum Git version in the spec and
   exercise an allowed repository owned by another user. Verify the supported
   result or the explicit unavailable state, with metadata-change limits recorded.

Linear records the current implementer for each step, who owns that step's
completion. Keep one writer per path and review the assembled
diff before starting the next overlapping step.

## Git configuration isolation

The first implementer can use the private common-directory approach. Run
bounded Git discovery in the original ownership context, then resolve the
relevant effective configuration, including applicable includes and
per-worktree settings. Treat a configured clean/process filter as unavailable.
Build the private config from validated repository format and positively
selected read settings. Keep include directives and private worktree config
loading out of that config. The status, diff and object readers must require
the isolated context and disable live global/system config. Preserve the
existing time, output and mutation limits.

Keep the original per-worktree Git directory for HEAD and index data, and
bind the worktree and object store explicitly. Supply the private common
directory with the backend's required read metadata for refs and workspace
attributes. Keep format validation explicit for SHA-256 and reftable. Use
bounded preparation and preserve protected `safe.directory` discovery before
explicit routing. Preserve the final Session and repository identity checks.

Disposable Git 2.55.0 probes verified nested, linked and unborn worktrees,
packed refs and split index. SHA-256 required its storage format in generated
config. A committed reftable case matched ordinary status and both staged and
unstaged diffs. A benign original config change left the isolated output
unchanged. Protected global ownership permission worked in the Git ownership
probe, while a repository-local entry could not grant initial discovery.

GEN-93 built this in `read_context.rs`: `ReadContext` is the only way the
Changes read runs status, diff or `cat-file`, and `git_read::discover` is left
for discovery and config reads. The private common directory links `refs`,
`packed-refs`, `reftable` and `info` from the repository and holds a generated
config. A crate test changes repository config, an include and per-worktree
config after preparation and shows that no reader runs the new commands while a
live reader does. A 2026-11-20 probe on Git 2.55.0 matched live status and
staged/unstaged numstat for files/reftable × SHA-1/SHA-256 in main, linked and
unborn linked worktrees and with a split index; the integration suite keeps
the SHA-256 and reftable cases. Older Git (the private context needs 2.32 for
`GIT_CONFIG_GLOBAL` and refuses rather than reads global config), a
repository owned by another user and concurrent metadata changes remain
unverified.

## Acceptance and checks

- Exercise ordinary and nested folders, linked worktrees and unborn history.
  Keep unavailable, changed workspace, clean and partial outcomes distinct.
- Verify descriptor and subprocess isolation with focused real-Git cases.
  Use inert configurations for policy checks and compare worktree, index and
  ref bytes before and after. Preserve support for the documented workspace
  types or record a concrete compatibility decision before building.
- Verify per-row copy with file-to-directory, directory-to-file and tracked
  file-type transitions in disposable repositories. Check the visible Pierre
  body and clipboard against the same patch, including configured prefixes.
- Select the checkpoint `working_changes` integration suite and affected
  `git_read` or engine checks. On the assembled app, run the documented
  `--ui-parity --case workspace-changes` journey for changed behavior. Use
  `C2-file` when the shared renderer changes.

## Implementation review

Review required. The 2026-11-18 review of `7196ca5` covered authorization,
Git and filesystem reads, refresh, patch display and copy. The dated
[review record](../journeys.md#gen-13-independent-foundation-review--2026-11-18)
links the findings. GEN-93 changed the reviewed Git read path on 2026-11-20
(self-checked only, no independent review).

The GEN-95 fix landed in `07b9db2`. Its
[result](https://linear.app/gencberke/issue/GEN-95) records focused binding
regressions and the native Changes flow. The
[verification record](../journeys.md#history-text-and-workspace-binding-fixes)
pins the earlier assembled tree, including its uncommitted changes. Linux and
atomic repository replacement were outside that verification.

2026-11-20, GPT-6 / Codex, lead chat `01a1f7ce-328c-7112-be5d-ed3bf59547c0`:
reviewed GEN-96's assembled per-row producer (`working_changes.rs` blob
`0d0c142`), Pierre parser and renderer (`5e159cc`, `eae357d`) against the
Git, component and native cases. No blocking source findings for this slice.
GEN-99 remains open for partial status listings. The review of the earlier
GEN-93 isolation change remains outstanding.
