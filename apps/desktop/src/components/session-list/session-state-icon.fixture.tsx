import { ClockIcon, XCircleIcon } from '@/components/ui/icons'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { sessionStateLabel, type SessionState } from './session-list-view'
import { SessionStateIcon } from './session-state-icon'

// The approved list predates the Limited state, which has its own pending state below.
const states = (Object.keys(sessionStateLabel) as SessionState[]).filter((state) => state !== 'limited')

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

/**
 * Pending (GEN-72): the Limited state. 1 is wired: the Usage glyph in the warning tone. 2 shows a
 * clock while automatic resume is armed; 3 is T3 Code's failed mark in the warning tone.
 */
export const limitedVariants = defineFixture({
  render: () => (
    <SidebarFrame>
      <div className="flex h-7 items-center gap-2 px-2 text-row">
        <SessionStateIcon state="limited" />
        <span>1 · {sessionStateLabel.limited}</span>
      </div>
      <div className="flex h-7 items-center gap-2 px-2 text-row">
        <SessionStateIcon state="limited" />
        <span>2 · {sessionStateLabel.limited}</span>
      </div>
      <div className="flex h-7 items-center gap-2 px-2 text-row">
        <span className="flex size-4 shrink-0 items-center justify-center" aria-hidden="true">
          <ClockIcon className="size-3.5 text-status-warning" />
        </span>
        <span>2 · Resumes at 2:30 PM</span>
      </div>
      <div className="flex h-7 items-center gap-2 px-2 text-row">
        <span className="flex size-4 shrink-0 items-center justify-center" aria-hidden="true">
          <XCircleIcon className="size-3.5 text-status-warning" />
        </span>
        <span>3 · {sessionStateLabel.limited}</span>
      </div>
    </SidebarFrame>
  )
})
