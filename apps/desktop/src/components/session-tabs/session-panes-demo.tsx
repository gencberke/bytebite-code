// Fixture support: two Sessions side by side on fixed data.
import { settledTurns } from '@/components/app-shell/session-screen-demo'
import { ComposerDemo } from '@/components/composer/composer-demo'
import { SessionInspector } from '@/components/session-inspector/session-inspector'
import { inspector } from '@/components/session-inspector/session-inspector-samples'
import { SessionActions } from '@/components/session-view/session-actions'
import { SessionView } from '@/components/session-view/session-view'
import { PanelTabsDemo } from '@/components/side-panel/panel-tabs-demo'
import { SessionTabsDemo } from './session-tabs-demo'
import { openSessionTabs } from './session-tabs'
import { PaneFrame, SessionPanes } from './session-panes'
import type { Layout } from './session-layout'

const ignore = () => {}
export const examples = [
  { id: 'idempotency', draft: 'Keep this workspace draft', tool: 'changes' },
  { id: 'backpressure', draft: 'Check edge cases', tool: 'files' }
] as const
const group = (index: number) => ({ key: String(index), tabs: openSessionTabs(examples[index]!.id) })
const layout: Layout = { axis: 'horizontal', first: group(0), second: group(1) }

export function SplitWorkspaceDemo({ tools }: { tools?: boolean }) {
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
