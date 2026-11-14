import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { HistoryEdge } from './history-edge'
// Pending D-38 loading/retry cue. Existing fixtures are unchanged.
const base = { firstVisiblePosition: 4, hasOlder: true, onLoad() {} }
export const loading = defineFixture({
  render: () => (
    <ChatFrame>
      <HistoryEdge view={{ ...base, loading: true }} />
    </ChatFrame>
  )
})
export const retry = defineFixture({
  render: () => (
    <ChatFrame>
      <HistoryEdge view={{ ...base, loading: false, error: 'Could not load older messages. Try again.' }} />
    </ChatFrame>
  )
})
