import type { ComponentProps } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFirstStudy } from './dashboard-chat-first-demo'

// Pending owner review: compare with the same states in dashboard-directions.
const preview = (props: ComponentProps<typeof ChatFirstStudy>) =>
  defineFixture({
    width: 1014,
    render: () => (
      <div className="h-200">
        <ChatFirstStudy {...props} />
      </div>
    )
  })
// The proposal: two layouts. Overview joins Balanced and Priorities.
export const overview = preview({ layout: 'overview', merged: true })
export const overviewChat = preview({ layout: 'overview', merged: true, opened: 'reply' })
export const overviewRecap = preview({ layout: 'overview', merged: true, opened: 'recap', usageOpen: false })
export const reading = preview({ layout: 'reading' })
export const readingChat = preview({ layout: 'reading', opened: 'reply', usageOpen: false })
// The two layouts it would join.
export const balanced = preview({ layout: 'overview' })
export const priorities = preview({ layout: 'priorities' })
