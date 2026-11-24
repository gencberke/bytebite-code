import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { sessions } from './session-list-samples'
import { SessionRow } from './session-row'

const devServer = {
  ...sessions.literature,
  state: 'background' as const,
  title: 'Composer load check',
  timeLabel: '3m',
  preview: 'The dev server is running at http://127.0.0.1:5179/ and the composer loads.'
}

/** Working (the agent), then background tasks only, then the other approved states. */
export const amongStates = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.literature} />
      <SessionRow session={devServer} />
      <SessionRow session={sessions.engineIpc} />
      <SessionRow session={sessions.designReference} />
      <SessionRow session={sessions.flakyTest} />
    </SidebarFrame>
  )
})

export const current = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.flakyTest} />
      <SessionRow session={devServer} current />
      <SessionRow session={sessions.engineIpc} />
    </SidebarFrame>
  )
})
