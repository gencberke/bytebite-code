import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { PanelTools } from './panel-tools'
import { changesTool, plannedTools, workspaceChangesTool } from './side-panel-samples'

// The side panel at its opening width, inside the inset panel's edge.
function Frame({ children }: { children: ReactNode }) {
  return <div className="flex h-96 w-120 flex-col rounded-xl border bg-panel text-foreground">{children}</div>
}

const ignore = () => undefined

/** What the app offers today: one tool, with what it holds. */
export const tools = defineFixture({
  render: () => (
    <Frame>
      <PanelTools tools={[changesTool]} onOpen={ignore} onClose={ignore} />
    </Frame>
  )
})

/** Not a Git repository, or the workspace counts are not complete yet: the summary stays short. */
export const workspaceTools = defineFixture({
  render: () => (
    <Frame>
      <PanelTools tools={[workspaceChangesTool]} onOpen={ignore} onClose={ignore} />
    </Frame>
  )
})

/** Pending design: how the list grows with the tools the owner named for later. */
export const withPlannedTools = defineFixture({
  render: () => (
    <Frame>
      <PanelTools tools={[changesTool, ...plannedTools]} onOpen={ignore} onClose={ignore} />
    </Frame>
  )
})
