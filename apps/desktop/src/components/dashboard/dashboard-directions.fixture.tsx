import { defineFixture } from '@/fixtures/define-fixture'
import { DashboardStudy, type Direction } from './dashboard-directions-demo'

// Provisional GEN-356 studies. The connected Dashboard still uses the original layout.
const preview = (direction: Direction, withReply = false) =>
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
