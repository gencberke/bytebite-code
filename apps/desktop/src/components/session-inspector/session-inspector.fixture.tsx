// Pending GEN-250 composite (D-62): the Session inspector, open from the window bar's right end.
import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionInspector } from './session-inspector'
import { contextUnknownInspector, inspector, noGitInspector, quietInspector } from './session-inspector-samples'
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
        <SessionInspector view={view} onOpenChanges={ignore} onOpenTasks={ignore} defaultOpen={open} />
        <SessionActions sidePanelOpen={false} onSidePanelOpenChange={ignore} onFork={ignore} />
      </WindowBarEnd>
    )
  })

/** Everything present: branch, model, context, changes and running tasks. */
export const everything = fixture(inspector)
export const noGit = fixture(noGitInspector)
export const noChanges = fixture({ ...inspector, changes: { files: 0 } })
export const noTasks = fixture({ ...inspector, tasks: { running: 0, labels: [] } })
/** A fresh Session: nothing changed, nothing running, another provider. */
export const quiet = fixture(quietInspector)
export const contextUnknown = fixture(contextUnknownInspector)
/** Closed: the control beside the side panel's, before it is opened. */
export const closed = fixture(inspector, false)
