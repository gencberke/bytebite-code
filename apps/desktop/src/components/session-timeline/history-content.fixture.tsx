import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { HistoryContent } from './history-content'
import { failedHistoryContent, loadingHistoryContent } from './history-content-samples'
// Pending addition; existing fixture states are unchanged.
export const loading = defineFixture({
  render: () => (
    <ChatFrame>
      <HistoryContent view={loadingHistoryContent} onRetry={() => {}} />
    </ChatFrame>
  )
})
export const retry = defineFixture({
  render: () => (
    <ChatFrame>
      <HistoryContent view={failedHistoryContent} onRetry={() => {}} />
    </ChatFrame>
  )
})
