import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import type { ComputerConnection } from '@/components/remote/session-computer'
import { draftTab } from './session-tabs'
import { SessionTabsDemo } from './session-tabs-demo'

// The main frame's top row. Select, close and + act on the local selection.
function Bar({ children }: { children: ReactNode }) {
  return <div className="flex h-bar items-center rounded-md border bg-panel px-2 text-foreground">{children}</div>
}

/**
 * Owner (2026-12-03): each tab ends with its Session's state as the sidebar row's icon, and its
 * title fades at its end. Close and "···" take the state's place on hover and keyboard focus only.
 */
export const openSessions = defineFixture({
  width: 900,
  render: () => (
    <Bar>
      <SessionTabsDemo />
    </Bar>
  )
})

const onComputer = (connection: ComputerConnection, kind: 'laptop' | 'desktop' = 'laptop') => (
  <Bar>
    <SessionTabsDemo computer={{ name: 'Mac Air', kind, remote: true, connection }} />
  </Bar>
)
/** Sessions on another computer: its device after the provider, or what its connection is going through. Pending owner review. */
export const remoteSessions = defineFixture({
  width: 900,
  render: () => (
    <div className="flex flex-col gap-3">
      {onComputer('connected')}
      {onComputer('connected', 'desktop')}
      {onComputer('reconnecting')}
      {onComputer('restored')}
      {onComputer('offline')}
    </div>
  )
})

export const draftCurrent = defineFixture({
  width: 900,
  render: () => (
    <Bar>
      <SessionTabsDemo open={['idempotency', 'backpressure', draftTab]} draft />
    </Bar>
  )
})

/** The strip is never empty: one draft tab, with nothing to close. */
export const draftOnly = defineFixture({
  width: 900,
  render: () => (
    <Bar>
      <SessionTabsDemo open={[draftTab]} draft />
    </Bar>
  )
})

/** Tabs shrink to their minimum, then the strip scrolls. */
export const crowded = defineFixture({
  width: 900,
  render: () => (
    <Bar>
      <SessionTabsDemo
        open={[
          'idempotency',
          'engineIpc',
          'backpressure',
          'designReference',
          'flakyTest',
          'outline',
          'literature',
          'question'
        ]}
      />
    </Bar>
  )
})

/**
 * Owner approved (2026-11-20, GEN-130, D-55): a Session tab's actions behind its "···", which shows
 * on hover and focus beside the close button. The window bar keeps no "More" menu of its own.
 */
export const tabActionsMenuOpen = defineFixture({
  width: 900,
  render: () => (
    <div className="h-96">
      <Bar>
        <SessionTabsDemo openMenuId="engineIpc" />
      </Bar>
    </div>
  )
})
