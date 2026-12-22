import { defineFixture } from '@/fixtures/define-fixture'
import type { DashboardLayout } from '@/lib/dashboard-layout'
import { DashboardStudy } from './dashboard-directions-demo'

// Shared project, usage and chat examples across the selectable layouts.
const preview = (direction: DashboardLayout, withReply = false) =>
  defineFixture({
    width: 1014,
    render: () => (
      <div className="h-200">
        <DashboardStudy direction={direction} withReply={withReply} />
      </div>
    )
  })
export const balanced = preview('overview')
export const priorities = preview('priorities')
export const reading = preview('reading')
export const balancedChat = preview('overview', true)
export const prioritiesChat = preview('priorities', true)
export const readingChat = preview('reading', true)
