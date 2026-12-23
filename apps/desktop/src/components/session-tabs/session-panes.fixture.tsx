// Provisional multi-Session states for the joint GEN-329 / GEN-366 / GEN-367 review.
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
  { id: 'backpressure', draft: 'Check edge cases', tool: 'files' },
  { id: 'engineIpc', draft: 'Include the parser notes' }
] as const
const group = (index: number) => ({ key: String(index), tabs: openSessionTabs(examples[index]!.id) })

function Workspace({ preview, tools }: { preview?: boolean; tools?: boolean }) {
  const layout: Layout = {
    axis: 'horizontal',
    first: group(0),
    second: preview ? group(1) : { axis: 'vertical', first: group(2), second: group(1) }
  }
  return (
    <SessionScreen
      sidebar={<ProjectViewSample />}
      center={
        <SessionPanes
          layout={layout}
          focused={preview ? '1' : '2'}
          preview={preview ? { key: '1', direction: 'top' } : undefined}
          onFocus={ignore}
          render={(key) => {
            const example = examples[Number(key)]!
            const tool = tools && 'tool' in example ? example.tool : undefined
            return (
              <PaneFrame
                onClose={ignore}
                tabs={<SessionTabsDemo open={[example.id]} selected={example.id} />}
                actions={
                  <SessionActions
                    inspector={
                      <SessionInspector
                        view={inspector}
                        onOpenChanges={ignore}
                        onShowTask={ignore}
                        onStopTask={ignore}
                      />
                    }
                    sidePanelOpen={!!tool}
                    onSidePanelOpenChange={ignore}
                  />
                }
                panel={tool && <PanelTabsDemo current={tool} />}
              >
                <SessionView timeline={settledTurns} composer={<ComposerDemo draft={example.draft} />} />
              </PaneFrame>
            )
          }}
        />
      }
    />
  )
}

export const splitPreview = defineFixture({ width: 1280, render: () => <Workspace preview /> })
export const nestedDrafts = defineFixture({ width: 1280, render: () => <Workspace /> })
export const nestedTools = defineFixture({ width: 1280, render: () => <Workspace tools /> })
