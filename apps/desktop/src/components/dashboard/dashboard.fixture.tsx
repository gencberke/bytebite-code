import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import { DashboardStudy } from './dashboard-demo'
import { recaps, sampleTurn } from './dashboard-samples'
import type { DashboardView } from './dashboard-view'

const preview = (initial?: Partial<DashboardView>, width = 1014, notice?: ReactNode) =>
  defineFixture({
    width,
    render: () => (
      <div className="h-200">
        <DashboardStudy initial={initial} notice={notice} />
      </div>
    )
  })
const project = recaps[0]!.project
const opened = [{ projectId: project, before: 0 }]

export const overview = preview()
export const conversation = preview({ turns: [sampleTurn] })
export const recap = preview({ selectedProject: project, opened, usageFolded: true })
export const answering = preview({
  selectedProject: project,
  opened,
  prompt: 'What is left before review?',
  asking: 'What is left before review?',
  busy: 'Thinking…'
})
export const reading = preview({ layout: 'reading' })
export const readingConversation = preview({ layout: 'reading', turns: [sampleTurn] })
export const quiet = preview({ rows: [], cards: [], history: undefined, usage: { providers: [] }, model: '' })
export const narrow = preview({ turns: [sampleTurn] }, 560)
export const narrowReading = preview({ layout: 'reading', turns: [sampleTurn] }, 560)
/** An action that failed while the Dashboard was in view, such as a sidebar rename. */
const failed = <ActionErrorNotice error="Another session is working in ~/code/ledger-api." onDismiss={() => {}} />
export const actionFailed = preview(undefined, 1014, failed)
export const narrowActionFailed = preview({ turns: [sampleTurn] }, 560, failed)
