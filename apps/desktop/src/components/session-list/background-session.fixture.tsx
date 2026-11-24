// Pending GEN-250 (not approved): the sidebar row of a Session with background tasks running and
// no Turn active, among the approved rows it must sit with unnoticed. Its second line stays the
// latest reply, as every row's does.
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { BackgroundSessionRow } from './background-session-row'
import { sessions } from './session-list-samples'
import { SessionRow } from './session-row'

const devServer = {
  ...sessions.literature,
  title: 'Composer load check',
  timeLabel: '3m',
  preview: 'The dev server is running at http://127.0.0.1:5179/ and the composer loads.'
}

/** Working (the agent), then background tasks only, then the other approved states. */
export const amongStates = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.literature} />
      <BackgroundSessionRow session={devServer} />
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
      <BackgroundSessionRow session={devServer} current />
      <SessionRow session={sessions.engineIpc} />
    </SidebarFrame>
  )
})
