import { SessionInteractionDemo } from './session-interaction-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { SessionCard } from './session-card'
import { sessions } from './session-list-samples'

/** Needs you: each card says why by its mark alone. */
export const needsYou = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.idempotency} current />
      <SessionCard session={sessions.engineIpc} />
      <SessionCard session={sessions.question} />
      <SessionCard session={sessions.outline} />
      <SessionCard session={sessions.relatedWork} />
    </SidebarFrame>
  )
})

/** A held queue (GEN-245): its messages wait for Resume, so the card keeps its mark, read or not. */
export const queuePaused = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard session={sessions.heldQueue} />
      <SessionCard session={{ ...sessions.heldQueue, unread: true }} />
    </SidebarFrame>
  )
})

export const recent = defineFixture({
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
