import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { sessions } from './session-list-samples'
import { SessionCard } from './session-card'
import { SessionRow } from './session-row'

const devServer = {
  ...sessions.literature,
  state: 'done' as const,
  hasBackgroundTask: true,
  title: 'Composer load check',
  timeLabel: '3m',
  preview: 'The dev server is running at http://127.0.0.1:5179/ and the composer loads.'
}

/** A running Turn, agents still at work after their Turn (Working as well) and a completed Turn with a live server. */
export const amongStates = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.literature} />
      <SessionRow session={{ ...sessions.literature, title: 'Review in progress', state: 'working' }} />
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
      <SessionRow session={{ ...devServer, state: 'idle' }} current />
      <SessionRow session={sessions.engineIpc} />
    </SidebarFrame>
  )
})

export const completedPreview = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={{ ...devServer, unread: true }} />
    </SidebarFrame>
  )
})

export const readPreview = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={{ ...devServer, state: 'idle' }} />
    </SidebarFrame>
  )
})
