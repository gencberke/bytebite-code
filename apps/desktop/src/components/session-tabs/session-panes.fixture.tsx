// Provisional multi-Session states for the joint GEN-329 / GEN-366 / GEN-367 review.
import type { ReactNode } from 'react'
import { SessionScreen, settledTurns } from '@/components/app-shell/session-screen-demo'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { ProjectViewSample } from '@/components/session-list/sidebar-samples'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionTabsDemo } from './session-tabs-demo'
import { openSessionTabs } from './session-tabs'
import { PaneFrame, SessionPanes } from './session-panes'
import type { Layout } from './session-layout'

const ignore = () => {}
const examples = [
  { id: 'idempotency', draft: 'Keep this workspace draft', tool: 'changes' },
  { id: 'backpressure', draft: 'Check edge cases', tool: 'files' }
] as const
const group = (index: number) => ({ key: String(index), tabs: openSessionTabs(examples[index]!.id) })
const layout: Layout = { axis: 'horizontal', first: group(0), second: group(1) }

function Workspace({ tools }: { tools?: boolean }) {
  return (
    <SessionPanes
      layout={layout}
      focused="1"
      onFocus={ignore}
      render={(key) => {
        const example = examples[Number(key)]!
        return (
          <PaneFrame
            onClose={ignore}
            tabs={<SessionTabsDemo open={[example.id]} selected={example.id} />}
            actions={
              <SessionActions
                inspector={
                  <SessionInspector view={inspector} onOpenChanges={ignore} onShowTask={ignore} onStopTask={ignore} />
                }
                sidePanelOpen={!!tools}
                onSidePanelOpenChange={ignore}
              />
            }
            panel={tools && <PanelTabsDemo current={example.tool} />}
          >
            <SessionView timeline={settledTurns} composer={<ComposerDemo draft={example.draft} />} />
          </PaneFrame>
        )
      }}
    />
  )
}

const screen = (center: ReactNode) => <SessionScreen sidebar={<ProjectViewSample />} center={center} />

/** One conversation, with the half a dropped Session would take. */
export const splitPreview = defineFixture({
  width: 1280,
  render: () =>
    screen(
      <div data-split-preview="right" className="relative flex min-h-0 flex-1 flex-col">
        <SessionView timeline={settledTurns} composer={<ComposerDemo draft={examples[0].draft} />} />
      </div>
    )
})
export const twoDrafts = defineFixture({ width: 1280, render: () => screen(<Workspace />) })
export const twoTools = defineFixture({ width: 1280, render: () => screen(<Workspace tools />) })
/** Panes under 400px show the tools in place of the conversation. */
export const narrowTools = defineFixture({ width: 1014, render: () => screen(<Workspace tools />) })
