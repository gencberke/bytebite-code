import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { sessionStateLabel, type SessionState } from './session-list-view'
import { SessionStateIcon } from './session-state-icon'

const states = Object.keys(sessionStateLabel) as SessionState[]

export const allStates = defineFixture({
  render: () => (
    <SidebarFrame>
      {states.map((state) => (
        <div key={state} className="flex h-7 items-center gap-2 px-2 text-row">
          <SessionStateIcon state={state} />
          <span className={state === 'idle' ? 'pl-6 text-muted-foreground' : undefined}>
            {sessionStateLabel[state]}
          </span>
        </div>
      ))}
    </SidebarFrame>
  )
})
