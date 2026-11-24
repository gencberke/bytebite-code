// Pending GEN-250 composite (D-62): the Session popover, open from the window bar's end. It lists
// the Session's background tasks; nothing about them sits above the composer.
import type { ReactNode } from 'react'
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
