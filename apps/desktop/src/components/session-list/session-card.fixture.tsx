import { SessionInteractionDemo } from './session-interaction-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { SessionCard } from './session-card'
import { sessions } from './session-list-samples'

export const needsYouWithStateLabels = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.idempotency} showStateLabel current />
      <SessionCard session={sessions.engineIpc} showStateLabel />
      <SessionCard session={sessions.question} showStateLabel />
      <SessionCard session={sessions.outline} showStateLabel />
      <SessionCard session={sessions.relatedWork} showStateLabel />
    </SidebarFrame>
  )
})

export const withTime = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.literature} />
      <SessionCard session={sessions.designReference} />
      <SessionCard session={sessions.flakyTest} />
    </SidebarFrame>
  )
})

export const shortPreviewAndLongTitle = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={{ ...sessions.flakyTest, preview: 'Done.' }} />
      <SessionCard
        session={{
          ...sessions.designReference,
          title: 'Design reference HTML for the sidebar, the composer and the request cards'
        }}
      />
    </SidebarFrame>
  )
})

export const keyboardAndPointer = defineFixture({ render: () => <SessionInteractionDemo variant="card" /> })
