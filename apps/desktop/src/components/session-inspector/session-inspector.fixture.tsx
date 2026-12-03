// Pending GEN-250 composite (D-62): the Session popover, open from the window bar's end. It lists
// the Session's background tasks; nothing about them sits above the composer.
import { useState, type ReactNode } from 'react'
import { BranchPicker } from '@/components/composer/branch-picker'
import { branches } from '@/components/composer/branch-picker-samples'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionInspector } from './session-inspector'
import {
  contextUnknownInspector,
  endedOnlyInspector,
  inspector,
  noGitInspector,
  noTasksInspector,
  severalTasksInspector,
  stopUnconfirmedInspector,
  stoppingInspector
} from './session-inspector-samples'
import type { SessionInspectorView } from './session-inspector-view'

const ignore = () => undefined

/** The right end of the window bar on the chrome, with room below for the popover. */
function WindowBarEnd({ children }: { children: ReactNode }) {
  return (
    <div className="flex h-110 w-120 flex-col bg-sidebar">
      <div className="flex h-bar items-center justify-end gap-0.5 pr-2">{children}</div>
    </div>
  )
}

const fixture = (view: SessionInspectorView, open = true) =>
  defineFixture({
    render: () => (
      <WindowBarEnd>
        <SessionInspector
          view={view}
          onOpenChanges={ignore}
          onShowTask={ignore}
          onStopTask={ignore}
          defaultOpen={open}
        />
        <SessionActions sidePanelOpen={false} onSidePanelOpenChange={ignore} onFork={ignore} />
      </WindowBarEnd>
    )
  })

/** Branch, changes, one task running and two ended, model and context. */
export const everything = fixture(inspector)
export const severalTasks = fixture(severalTasksInspector)
export const oneStopping = fixture(stoppingInspector)
export const stopNotConfirmed = fixture(stopUnconfirmedInspector)
/** All tasks ended: only their count. */
export const tasksEnded = fixture(endedOnlyInspector)
/** No background tasks and no changes: those rows say so or leave. */
export const noTasks = fixture(noTasksInspector)
export const noGit = fixture(noGitInspector)
export const contextUnknown = fixture(contextUnknownInspector)
/** Closed with a task running: the trigger carries the ring and the count. */
export const closed = fixture(inspector, false)
/** Closed with nothing running: the plain trigger. */
export const closedQuiet = fixture(noTasksInspector, false)

/**
 * Pending (GEN-290): an open Session's branch picker, which left the line under the composer.
 * The folder's glyph leads the row and the branch is the checkout label that switches it.
 */
function BranchControl({ open: pinned = false }: { open?: boolean }) {
  const [branch, setBranch] = useState('main')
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
