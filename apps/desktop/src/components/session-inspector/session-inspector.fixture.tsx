// Pending GEN-250 composite (D-62): the Session popover, open from the window bar's end. It lists
// the Session's background tasks; nothing about them sits above the composer.
import { documentAttachment, sentImage } from '@/components/attachments/attachment-samples'
import { useState } from 'react'
import { BranchPicker } from '@/components/composer/branch-picker'
import { branches } from '@/components/composer/branch-picker-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { WindowBarEnd } from '@/fixtures/window-bar-frame'
import type { SessionComputer } from '@/components/remote/session-computer'
import { SessionActions } from '@/components/session-view/session-actions'
import type { LocalHistory } from './local-history'
import { SessionInspector } from './session-inspector'
import {
  contextUnknownInspector,
  endedOnlyInspector,
  inspector,
  noGitInspector,
  noTasksInspector,
  severalTasksInspector,
  stopUnconfirmedInspector,
  stoppingInspector,
  subagentAfterTurnInspector,
  subagentsInspector
} from './session-inspector-samples'
import type { SessionInspectorView } from './session-inspector-view'

const ignore = () => undefined

const fixture = (
  view: SessionInspectorView,
  open = true,
  withAttachments = false,
  computer?: SessionComputer,
  localHistory?: LocalHistory
) =>
  defineFixture({
    render: () => (
      <WindowBarEnd>
        <SessionInspector
          loadAttachments={
            withAttachments
              ? async () => ({
                  total: 3,
                  entries: [
                    sentImage,
                    { ...documentAttachment, id: 'csv', name: 'budget.csv', sizeLabel: '22 B' },
                    { ...documentAttachment, id: 'paste', name: 'pasted-text.txt', sizeLabel: '106 KB' }
                  ].map((detail) => ({ detail, inspect: ignore }))
                })
              : undefined
          }
          view={view}
          computer={computer}
          localHistory={localHistory}
          onOpenChanges={ignore}
          onOpenSubagents={ignore}
          onShowTask={ignore}
          onStopTask={ignore}
          // As the app: the branch is the switchable label wherever Git lists branches.
          branchControl={
            view.workspace.git === 'none' ? undefined : <BranchControl initial={view.workspace.git.branch} />
          }
          defaultOpen={open}
        />
        <SessionActions sidePanelOpen={false} onSidePanelOpenChange={ignore} onFork={ignore} />
      </WindowBarEnd>
    )
  })

/** Branch, changes, one task running and two ended, model and context. */
export const everything = fixture(inspector)
export const attachments = fixture(
  {
    ...noTasksInspector,
    context: { fraction: 0.69, usedLabel: '179,179', windowLabel: '258,400' }
  },
  true,
  true
)
const terminalReplies: LocalHistory = { id: 'sample', attached: false, refresh: async () => 2 }
const resume = 'codex resume 4f607aed-bc67-4768-86b7-b598d6ed1cd6'
const idleInspector: SessionInspectorView = {
  ...inspector,
  tasks: { live: [], ended: 0 },
  profileHome: '/Users/sam/.codex',
  resumeCommand: { command: resume, automatic: true }
}
/** An idle Session: its resume command, and the way to bring the CLI's replies back. */
export const exportSession = fixture(idleInspector, true, true, undefined, terminalReplies)
/** Where one command cannot carry the folder and profile: each is copied on its own. */
export const exportSessionSeparately = fixture(
  { ...idleInspector, resumeCommand: { command: resume, automatic: false } },
  true,
  false,
  undefined,
  terminalReplies
)
/** The computer the Session runs on, and its connection while it is not simply there. Pending owner review. */
export const onThisComputer = fixture(noTasksInspector, true, false, {
  name: 'Mac Air',
  kind: 'laptop',
  remote: false,
  connection: 'connected'
})
const server = { name: 'Mac Server', kind: 'desktop', remote: true } as const
export const onAnotherComputer = fixture(noTasksInspector, true, false, { ...server, connection: 'connected' })
export const computerReconnecting = fixture(noTasksInspector, true, false, { ...server, connection: 'reconnecting' })
export const computerRestored = fixture(noTasksInspector, true, false, { ...server, connection: 'restored' })
export const computerOffline = fixture(noTasksInspector, true, false, { ...server, connection: 'offline' })
export const severalTasks = fixture(severalTasksInspector)
export const oneStopping = fixture(stoppingInspector)
export const stopNotConfirmed = fixture(stopUnconfirmedInspector)
/** All tasks ended: only their count. */
export const tasksEnded = fixture(endedOnlyInspector)
/** No background tasks and no changes: those rows say so or leave. */
export const noTasks = fixture(noTasksInspector)
export const noGit = fixture(noGitInspector)
export const contextUnknown = fixture(contextUnknownInspector)
/** The provider's own subagents next to Changes, with how many still run; never background tasks. */
export const subagents = fixture(subagentsInspector)
/** Closed while a subagent runs after its Turn: the trigger's ring and count, named as a subagent. */
export const subagentRunningClosed = fixture(subagentAfterTurnInspector, false)
/** Closed with a task running: the trigger carries the ring and the count. */
export const closed = fixture(inspector, false)
/** Closed with nothing running: the plain trigger. */
export const closedQuiet = fixture(noTasksInspector, false)

/**
 * An open Session's branch picker (GEN-290), which left the line under the composer.
 * The folder's glyph leads the row and the branch is the checkout label that switches it.
 */
function BranchControl({ open: pinned = false, initial = 'main' }: { open?: boolean; initial?: string }) {
  const [branch, setBranch] = useState(initial)
  const [open, setOpen] = useState(pinned)
  return (
    <BranchPicker
      checkout={{ label: branch, isWorktree: false, detached: false }}
      list={{ status: 'ready', branches: branches.map((row) => ({ ...row, current: row.name === branch })) }}
      open={open}
      onOpenChange={setOpen}
      onPick={(name) => {
        setBranch(name)
        setOpen(false)
      }}
      onConfirm={ignore}
      pinned={pinned}
    />
  )
}

const branchFixture = (pickerOpen: boolean) =>
  defineFixture({
    render: () => (
      <WindowBarEnd>
        <SessionInspector
          view={inspector}
          onOpenChanges={ignore}
          onShowTask={ignore}
          onStopTask={ignore}
          branchControl={<BranchControl open={pickerOpen} />}
          defaultOpen
        />
        <SessionActions sidePanelOpen={false} onSidePanelOpenChange={ignore} onFork={ignore} />
      </WindowBarEnd>
    )
  })

export const branchControl = branchFixture(false)
/** The branch's list open from the details, below its label. */
export const branchControlOpen = branchFixture(true)

const worktreeInspector: SessionInspectorView = {
  ...inspector,
  workspace: {
    name: 'bytebite-1a2b3c4d-9f2e41c07b6d5a83',
    path: '~/Library/Application Support/dev.bytebite.code/worktrees/bytebite-code/bytebite-1a2b3c4d-9f2e41c07b6d5a83',
    git: { branch: 'bytebite/1a2b3c4d' },
    worktree: true
  }
}

const worktreeFixture = (view: SessionInspectorView, worktreeRow?: 'inline' | 'twoLines') =>
  defineFixture({
    render: () => (
      <WindowBarEnd>
        <SessionInspector
          view={view}
          onOpenChanges={ignore}
          onShowTask={ignore}
          onStopTask={ignore}
          branchControl={<BranchControl />}
          worktreeRow={worktreeRow}
          defaultOpen
        />
        <SessionActions sidePanelOpen={false} onSidePanelOpenChange={ignore} onFork={ignore} />
      </WindowBarEnd>
    )
  })

/** Pending (GEN-74), recommended (a): the worktree's mark and folder, with its branch, on one row. */
export const worktreeInline = worktreeFixture(worktreeInspector)
/** Pending (GEN-74), for comparison (b): the folder, then "Worktree" and its branch. */
export const worktreeTwoLines = worktreeFixture(worktreeInspector, 'twoLines')
/** Pending (GEN-74): the worktree's folder is gone; the Session refuses work and says where it was. */
export const worktreeUnavailable = worktreeFixture({
  ...worktreeInspector,
  workspace: {
    ...worktreeInspector.workspace,
    git: 'none',
    unavailable: 'Worktree folder is unavailable'
  }
})
/** Pending (GEN-74): Git is making the worktree; no branch is shown or offered until it is ready. */
export const worktreeCreating = worktreeFixture({
  ...worktreeInspector,
  workspace: { ...worktreeInspector.workspace, git: 'none', unavailable: 'Creating worktree…' }
})
/** Pending (GEN-74): creation failed or was stopped; the next message makes the worktree again. */
export const worktreeNotCreated = worktreeFixture({
  ...worktreeInspector,
  workspace: { ...worktreeInspector.workspace, git: 'none', unavailable: 'Worktree not created' }
})
