import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { draftTab } from './session-tabs'
import { SessionTabsDemo } from './session-tabs-demo'

// The window bar over the panel, on the chrome. Select, close and + act on the local selection.
function Bar({ children }: { children: ReactNode }) {
  return <div className="flex h-bar items-center rounded-md border bg-sidebar px-2 text-sidebar-foreground">{children}</div>
}

export const openSessions = defineFixture({ width: 900, render: () => <Bar><SessionTabsDemo /></Bar> })

export const draftCurrent = defineFixture({
  width: 900,
  render: () => (
    <Bar>
      <SessionTabsDemo open={['idempotency', 'backpressure', draftTab]} draft />
    </Bar>
  )
})

/** The strip is never empty: one draft tab, with nothing to close. */
export const draftOnly = defineFixture({ width: 900, render: () => <Bar><SessionTabsDemo open={[draftTab]} draft /></Bar> })

/** Tabs shrink to their minimum, then the strip scrolls. */
export const crowded = defineFixture({
  width: 900,
  render: () => (
    <Bar>
      <SessionTabsDemo
        open={['idempotency', 'engineIpc', 'backpressure', 'designReference', 'flakyTest', 'outline', 'literature', 'question']}
      />
    </Bar>
  )
})
