import { SessionInteractionDemo } from './session-interaction-demo'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { sessions } from './session-list-samples'
import { SessionRow } from './session-row'

export const readUnreadAndStates = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.designReference} />
      <SessionRow session={sessions.engineIpc} />
      <SessionRow session={sessions.question} />
      <SessionRow session={sessions.literature} />
      <SessionRow session={sessions.flakyTest} />
      <SessionRow session={sessions.settlementStates} />
      <SessionRow session={sessions.outline} />
      <SessionRow session={sessions.relatedWork} />
      <SessionRow session={sessions.heldQueue} />
    </SidebarFrame>
  )
})

export const currentAmongSiblings = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.engineIpc} />
      <SessionRow session={sessions.idempotency} current />
      <SessionRow session={sessions.flakyTest} />
    </SidebarFrame>
  )
})

export const childrenCollapsedAndExpanded = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.idempotency} />
      <SessionRow session={sessions.idempotency} childrenExpanded />
      <SessionRow session={sessions.idempotencySubtask} depth={1} />
    </SidebarFrame>
  )
})

export const worktree = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.backpressure} />
    </SidebarFrame>
  )
})

export const longTitleAndBranch = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow
        session={{
          ...sessions.idempotency,
          title: 'Add idempotency keys to every payment endpoint and the retry worker',
          branch: { kind: 'branch', name: 'feat/idempotency-keys-for-payment-endpoints' }
        }}
      />
    </SidebarFrame>
  )
})

export const keyboardAndPointer = defineFixture({ render: () => <SessionInteractionDemo variant="row" /> })
