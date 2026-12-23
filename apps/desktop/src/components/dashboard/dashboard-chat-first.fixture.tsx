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
// Two directions for Balanced.
export const tiles = preview({ layout: 'overview' })
export const tilesChat = preview({ layout: 'overview', opened: 'reply' })
export const tilesRecap = preview({ layout: 'overview', opened: 'recap' })
export const column = preview({ layout: 'overview', balanced: 'column' })
export const columnChat = preview({ layout: 'overview', balanced: 'column', opened: 'reply' })
export const priorities = preview({ layout: 'priorities' })
export const prioritiesChat = preview({ layout: 'priorities', opened: 'reply' })
export const reading = preview({ layout: 'reading' })
export const readingChat = preview({ layout: 'reading', opened: 'reply' })
