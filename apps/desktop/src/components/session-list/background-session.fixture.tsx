// Pending GEN-250 (not approved): the sidebar row of a Session with background work running and
// no Turn active, among the approved Working, needs-attention and idle rows.
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { BackgroundSessionRow, BackgroundStateIcon, backgroundStateLabel } from './background-session-row'
import { sessions } from './session-list-samples'
import { SessionRow } from './session-row'
import { SessionStateIcon } from './session-state-icon'
import { sessionStateLabel } from './session-list-view'

const devServer = {
  ...sessions.literature,
  title: 'Composer load check',
  timeLabel: '3m',
  preview: 'npm run dev in background'
}

const reviewer = {
  ...sessions.outline,
  title: 'Reader change review',
  timeLabel: '1m',
  preview: 'Waiting for reviewer agent'
}

/** The proposed row among the states it must be told apart from. */
export const amongStates = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionRow session={sessions.literature} />
      <BackgroundSessionRow session={devServer} />
      <BackgroundSessionRow session={reviewer} />
      <SessionRow session={sessions.engineIpc} />
      <SessionRow session={sessions.question} />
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

/** The state icons with their labels, the proposed one after Working. */
export const icons = defineFixture({
  render: () => (
    <SidebarFrame>
      {(['working', 'needs-approval', 'needs-answer', 'done'] as const).map((state) => (
        <div key={state} className="flex h-7 items-center gap-2 px-2 text-row">
          <SessionStateIcon state={state} />
          <span>{sessionStateLabel[state]}</span>
        </div>
      ))}
      <div className="flex h-7 items-center gap-2 px-2 text-row">
        <BackgroundStateIcon />
        <span aria-hidden="true">{backgroundStateLabel}</span>
      </div>
    </SidebarFrame>
  )
})
