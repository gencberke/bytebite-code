import { defineFixture } from '@/fixtures/define-fixture'
import type { DashboardLayout } from '@/lib/dashboard-layout'
import { ChatFirstStudy } from './dashboard-chat-first-demo'

// Pending owner review: compare with the same states in dashboard-directions.
const preview = (layout: DashboardLayout, opened?: 'reply' | 'recap') =>
  defineFixture({
    width: 1014,
    render: () => (
      <div className="h-200">
        <ChatFirstStudy layout={layout} opened={opened} />
      </div>
    )
  })
export const balanced = preview('overview')
export const priorities = preview('priorities')
export const reading = preview('reading')
export const balancedChat = preview('overview', 'reply')
export const prioritiesChat = preview('priorities', 'reply')
export const readingChat = preview('reading', 'reply')
export const balancedRecap = preview('overview', 'recap')
