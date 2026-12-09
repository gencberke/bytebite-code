# Status

Updated: 2026-12-09. Start here for the current product and checkout.
[Linear](https://linear.app/gencberke/project/sphyrna-e25be85fa014) holds package
progress, owner reviews and dependencies.

## Where things stand

ByteBite Code is the shipping app name ([D-58](decisions.md#d-58-the-app-ships-as-bytebite-code-first-release-010)).
The repository version is 0.2.16, the M2 release, installed on the owner's
Mac on 2026-12-09. The consolidated app connects Codex,
Claude Code, Antigravity and OpenCode Sessions, streaming, tools, permission choices,
Stop, queues, durable history, restart and resume, Projects and managed
workspaces.
History pages preserve the reader's place. The workspace Changes panel reads
real Git state, and Files opens from the right panel and chat links.
Follow the installed-app acceptance issue for provider-specific observations.

The [style guide](design/STYLEGUIDE.md) owns the shared UI system. The
[fixture checkpoint](design/ui-implementation-checkpoint.md) starts from the
owner-accepted Capy redesign (D-53, D-55) and lists later surface revisions.
Use the affected revision and its issue when comparing a changed surface.

## Now and next

- M2 was delivered as 0.2.16 on 2026-12-09: the signed package built from
  `ca9de4cd` (tag `v0.2.16`) is installed as `/Applications/ByteBite Code.app`,
  and the owner's store moved from schema 12 to 16 with its Sessions kept.
  The same day the owner had `c4ff0122` installed over it, still numbered
  0.2.16 by the owner's word (no new version): children delegated one after
  another share one group, whose header stacks their marks, and subagent
  lines stand a step taller. The app and store before it are in
  `ByteBite Code Backups/pre-0.2.16-grouping-20261209-182602`.
  On the release tree `pnpm check --quick` passed 15 of 15
  (`artifacts/check/latest-quick.json`); the full check's native run on
  `9d766839`, one test line earlier, left only the two cases that need a
  person (folder chooser and attachment picker); the nine M2 native cases
  (`m2-parity`, `limit-recovery`, `delegation`, `delegation-archive`,
  `delegation-push`, `opencode`, `compaction`, `keep-awake`, `resources`)
  passed. Live on the same code: Claude Code CL1 to CL7 on a separate
  sign-in, Codex L1 to L6 with CPL1 and DL1, the agent endpoint's call on
  Claude Code, Codex and OpenCode, OpenCode's five engine Turns, and eight
  cross-provider delegation cases. Not run on this tree: every live
  Antigravity case (its weekly quota was spent; the scripted suite passed,
  and its quota message arrives as reply text that ends the Turn normally,
  the undetected case [limit recovery](specs/limit-recovery.md) names), the
  live work-mode cases ([GEN-189](https://linear.app/gencberke/issue/GEN-189)),
  the live Claude Code compaction case, and the outside review planned for
  acceptance, which the owner dropped when its quota ran out. Open after the
  release: fork ([GEN-67](https://linear.app/gencberke/issue/GEN-67)),
  a worktree for a delegated child and the sender on an agent's message
  (GEN-69), compaction before the cache expires (GEN-73), OpenCode's
  unbuilt scripted native cases ([plan](plans/opencode-adapter.md)), and the
  owner's look at the delegated child's surfaces on GEN-69.
- M1 installed-app acceptance across both providers closed on 2026-11-29
  ([GEN-29](https://linear.app/gencberke/issue/GEN-29)). The archived
  [M1 plan](archive/m1-closeout-2026-12-07.md) records its technical order and check routes.
- The last pre-M2 pass closed on 2026-12-05 under
  [GEN-245](https://linear.app/gencberke/issue/GEN-245): queue, steer and Stop
  (GEN-292/293/294), the right panel (GEN-296), Settings and provider dead ends,
  low-rate motion (GEN-264/291), engine folder reads off the lock (GEN-157) and
  Show more in the sidebar (GEN-290). The owner accepted its visible parts the
  same day; its leftovers are filed or listed on
  [GEN-285](https://linear.app/gencberke/issue/GEN-285). M2 is next.
- The Antigravity provider's first slice is on `main`, passed its scripted and
  live acceptance scenarios and was accepted on 2026-12-05
  ([GEN-287](https://linear.app/gencberke/issue/GEN-287), D-70). The OpenCode
  adapter is in M2 ([GEN-302](https://linear.app/gencberke/issue/GEN-302)); the
  owner settled its spec's questions on 2026-12-06 (D-74 and the spec's Owner
  decisions), and its [build plan](plans/opencode-adapter.md) is on `main`.
  Slices 1 (the ACP client additions), 2 (the checks), 4 (Turns, with
  scripted and live acceptance), 5 (learned efforts), 4b (OpenCode's own
  subagents, with live OL6), 6 (the slash menu's list) and 7 (the agent
  endpoint, with one live call) are on `main`, and
  slice 3's visible rows wait
  for the owner; the real app registers the provider since slice 4 landed
  (lead, 2026-12-07). The owner's D-76 the same day made Full access
  OpenCode's only mode with no Plan, made Stop close the process when
  children are open, and let a working background child hold its runtime;
  the single-mode control and the dimmed mark wait for the owner. The plan
  lists the slices that follow.
- The first M2 work is on `main`: the Activity view
  ([GEN-77](https://linear.app/gencberke/issue/GEN-77)), Session archive
  ([GEN-45](https://linear.app/gencberke/issue/GEN-45)) and closing the window
  while work continues ([GEN-76](https://linear.app/gencberke/issue/GEN-76)).
  Their issues hold review state and gaps. This covers part of the M2 packages.
- The app keeps its shell with the card composer, New session's headline, the
  branch picker in the Session details and icon-only sidebar states; a group
  lists five Sessions before Show more
  ([GEN-290](https://linear.app/gencberke/issue/GEN-290)).
- M2 planning started on 2026-12-06.
  [D-71](decisions.md#d-71-m2-scope-and-choices-settled-at-its-start) holds the
  owner's choices and the [roadmap](roadmap.md#m2-delivery-order) the proposed
  order. Its first step, research with no app change, was recorded the same
  day in the four M2 findings documents of the
  [reference index](reference/README.md), and the owner chose one local
  endpoint for every provider
  ([D-72](decisions.md#d-72-agents-reach-the-app-through-one-local-endpoint-for-every-provider)).
  Step 2 was built on `main` overnight on 2026-12-06 at the owner's request:
  a Session in its own Git worktree
  ([GEN-74](https://linear.app/gencberke/issue/GEN-74)), macOS notifications
  ([GEN-41](https://linear.app/gencberke/issue/GEN-41)) and resuming after a
  usage limit ([GEN-72](https://linear.app/gencberke/issue/GEN-72)). Each spec
  was revised from T3 Code; choices that depart from it or that it leaves open
  are built as recommended and marked for the owner's review in the spec, and
  each visible part has pending design variants. Their issues hold the review
  state, checks and gaps. Step 3, the slash menu
  ([GEN-75](https://linear.app/gencberke/issue/GEN-75)), is on `main` with
  its review fixes and waits for the owner's review; its issue holds the
  checks, native cases and gaps. Step 4, provider subagents
  ([GEN-68](https://linear.app/gencberke/issue/GEN-68), with the
  [GEN-308](https://linear.app/gencberke/issue/GEN-308) redesign), is on
  `main` (it moved the store to schema 14; the agent endpoint's slice 3 moved it to 15) and waits for the owner's review. The agent endpoint
  ([GEN-300](https://linear.app/gencberke/issue/GEN-300)) has slices 1 to 3 on
  `main` (store schema 15): the loopback listener and per-connection
  credentials, the endpoint handed to Codex, Claude Code and Antigravity, and
  its tools, with which an agent reads, waits for, stops and starts other
  Sessions; the [plan](plans/agent-endpoint.md) holds slices 4 to 6 and the
  two outside reviews of 2026-12-07 with what they changed.
  A review of the assembled work on 2026-12-07 found it whole; the defects it
  found where features meet are fixed under
  [GEN-309](https://linear.app/gencberke/issue/GEN-309). The specs of step 7
  (fork, compaction, resource usage and Keep awake) were revised from the
  findings the same day and stay drafts; their new surfaces have pending
  design variants in the [checkpoint](design/ui-implementation-checkpoint.md).
  Delegated tasks and agent messages
  ([GEN-69](https://linear.app/gencberke/issue/GEN-69),
  [GEN-301](https://linear.app/gencberke/issue/GEN-301)) have slices 1 to 5 of
  their [plan](plans/session-delegation.md) on `main`: store schema 16, the
  `send_message` and `delegate` tools, each task's settlement and single
  result delivery, and the parent's Stop reaching its children. The owner
  answered the spec's six questions on 2026-12-07; the task tools
  `task_status` and `task_cancel`, depth 1 with eight running tasks per
  tree, the archive blocker with its two engine actions and the child
  notification rules followed the same day, then `task_answer`: the
  parent's agent answers its child's question and may deny an approval,
  and since the owner's answer of 2026-12-08 allow one once while its own
  Turn is at full access outside Plan; since the same answers, a child's
  open Request also reaches its parent's agent as one queued message from
  the child. Slice 7 (2026-12-07) shows a
  child in its parent's chat: its line with its own provider's mark and
  live progress, its Requests answered from the parent, its own history in
  the Subagents tab, Open Session, and a delivery Turn naming each child; a
  child is off the sidebar while its parent is active (D-77). Archiving a
  parent whose tasks run offers dialog A, the owner's choice: archive when
  they end (a waiting line with Cancel, and why a wait ended), stop them
  and archive, or cancel; a child whose parent is gone, or the user's own
  work in a child, notifies like any Session. The sixth outside review's
  delegation, desktop and endpoint findings are answered
  ([plan](plans/session-delegation.md#implementation-review)). The owner's answers of the
  same day are built: a child's line is its title alone, its usage shows
  its model id with its effort, and a parent whose own Turn has ended
  shows a running child as background work; several deliveries in one
  Turn stack their end lines, the owner's choice of 2026-12-08. Since D-79
  (2026-12-08) a child's result, Request and message reach the parent's
  agent inside its working Turn on all four providers, `delegate` and
  `task_wait` can wait for a result, a message to one's own settled child
  starts a new task there, and a child may message its parent whatever
  their levels; these ran live across providers
  ([findings](reference/m2-subagent-flow-findings.md)). The chat shows a
  line only for what the parent's agent received, the owner's variant C,
  compared natively by `--case delegation-push`. All of it waits for the
  owner In Review on GEN-69. Not built: `isolation: worktree` and the
  sender shown on an agent's message. The next steps are GEN-300 slices 4 to 6. Of step 7, resource
  usage and Keep awake ([GEN-44](https://linear.app/gencberke/issue/GEN-44))
  are on `main` since 2026-12-08 with the owner's variant A: the status bar's
  resource popover samples the app's and its providers' processes only while
  shown, and the cup keeps the Mac awake On, while an agent works, or Off.
  Checked on engine, host and scripted-connection tests; its native cases
  passed on 2026-12-08 and the owner's look remains. Compaction ([GEN-73](https://linear.app/gencberke/issue/GEN-73))
  has slices 1 to 4 of its [spec](specs/idle-compaction.md) on `main` since
  2026-12-08: `/compact` on Codex, Claude Code and Antigravity as a compaction
  Turn with its notice (the owner's variant A), queue, Stop, limit
  and restart rules, When you return on all three for a stale Session over
  200,000 tokens, silent in the shell unless it fails, and "Compact idle
  sessions" in Settings → General; no Compact/Keep choice on the composer
  (D-78). A running compaction always finishes: a message queued behind it
  waits and nothing the queue offers stops it (the owner's decision of
  2026-12-08, which removed Send now). Settings offers When you return and
  Never; Before the cache expires is not offered until slice 5, and OpenCode
  is left out. Checked on the engine with a real store and on the scripted
  peers; the native case and a live Codex run passed on 2026-12-08 before
  Send now was removed and the native case is not rerun since. The live
  Claude Code and Antigravity cases and the owner's look remain. The other M2 specs are
  still drafts in the [spec index](specs/README.md), revised when their
  issue starts.
- Claude Code sign-outs ([GEN-298](https://linear.app/gencberke/issue/GEN-298)):
  on `main` since 2026-12-07, the app lets each Claude process end by itself
  before killing it ([Claude spec](specs/claude-code.md#ending-a-claude-process)),
  keeps an agent session's `CLAUDECODE` and `CLAUDE_CODE_*` variables from the
  processes it starts, and logs a signed-out check as `provider.signed_out`.
  Checked on scripted Claude only; whether it ends the sign-outs is unverified.
- The [roadmap](roadmap.md#later-milestone-work-in-linear) links the M2 and M3
  package inventories. Use the [issue policy](workflows/linear.md) to add work.
  [GEN-55](https://linear.app/gencberke/issue/GEN-55) indexes earlier structural work.

## Before you work

- `main` is the shared daily checkout and may contain another session's edits.
  Follow the [Git rules](working-agreement.md#git) and inspect the worktree
  before editing. Use `git worktree list` for the current inventory. Retired
  checkouts can be restored from dated manifests under `artifacts/recovery/`.
- Evidence under `artifacts/` is local. Check results record source identity.
  For check state use `artifacts/check/latest-quick.json` or the full-run
  `latest.json`. See [testing](testing.md#command-routes) for the outcomes.
- Use impact-based checks. Native runs open windows and follow D-48. Live
  runs with Claude Haiku 5.5 or GPT-6 Luna at medium effort follow
  [D-63](decisions.md#d-63-live-runs-with-claude-haiku-55-and-gpt-6-luna-at-medium-need-no-further-permission),
  and Antigravity runs with Gemini 4 Hydrogen at medium follow D-73.
  Other models or efforts require the owner's word. Native tests script only
  the external provider. Record physical macOS picker cases as needing a
  person when they lack physical input.
- Earlier delivery evidence is in [the journey record](journeys.md).
  Later observations are in issue results. The
  [archive](archive/README.md) and [old identifier map](backlog.md#old-identifiers)
  preserve earlier assignments and records.
