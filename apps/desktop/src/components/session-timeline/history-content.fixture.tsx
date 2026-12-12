import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { AssistantMessage } from './assistant-message'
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

/** The provider replaced an inline live reply and its full answer is still loading. */
export const loadingReplacement = defineFixture({
  render: () => (
    <ChatFrame>
      <div data-slot="loading-reply">
        <HistoryContent view={loadingHistoryContent} onRetry={() => {}}>
          <AssistantMessage message={{ text: 'Codex peer is working.', timeLabel: '' }} />
        </HistoryContent>
      </div>
    </ChatFrame>
  )
})
