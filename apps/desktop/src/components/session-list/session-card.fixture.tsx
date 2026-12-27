import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { sessionCardLayouts, type HarnessPlace } from '@/lib/session-card-layout'
import { SessionCard } from './session-card'
import { SessionInteractionDemo } from './session-interaction-demo'
import { sessions } from './session-list-samples'

const server = { name: 'mac-server', kind: 'desktop', online: true } as const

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

/** The list holds several computers: each card names its own after the Project. */
export const devices = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionCard
        session={{ ...sessions.idempotency, device: { name: 'Mac Server', kind: 'desktop', online: true } }}
      />
      <SessionCard
        session={{ ...sessions.engineIpc, device: { name: 'Mac Air', kind: 'laptop', online: true } }}
        current
      />
      <SessionCard
        session={{ ...sessions.designReference, device: { name: 'Windows', kind: 'desktop', online: false } }}
      />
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

/** The layouts of Settings → Sidebar over the same Sessions, with the harness mark in either place. */
const everyLayout = (harness: HarnessPlace) => defineFixture({ render: () => <Layouts harness={harness} /> })
export const layouts = everyLayout('start')
export const layoutsWithHarnessAtEnd = everyLayout('end')

function Layouts({ harness }: { harness: HarnessPlace }) {
  return (
    <div className="flex gap-4">
      {sessionCardLayouts.map((layout) => (
        <SidebarFrame key={layout}>
          <SessionCard
            layout={layout}
            harness={harness}
            session={{ ...sessions.backpressure, device: server }}
            current
          />
          <SessionCard layout={layout} harness={harness} session={sessions.engineIpc} />
          <SessionCard layout={layout} harness={harness} session={{ ...sessions.idempotency, childCount: 2 }} />
          <SessionCard
            layout={layout}
            harness={harness}
            session={{ ...sessions.flakyTest, device: { ...server, online: false } }}
          />
          <SessionCard layout={layout} harness={harness} session={{ ...sessions.literature, project: undefined }} />
        </SidebarFrame>
      ))}
    </div>
  )
}
