import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { longPrompt, prompt } from './timeline-samples'
import { UserMessage } from './user-message'

export const sentSendingFailed = defineFixture({
  render: () => (
    <ChatFrame>
      <UserMessage message={prompt} />
      <UserMessage message={{ ...prompt, text: 'Also check the CI logs.', delivery: 'sending' }} />
      <UserMessage message={{ ...prompt, text: 'And open a draft PR.', delivery: 'failed' }} />
    </ChatFrame>
  )
})

export const longMessageFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <UserMessage message={longPrompt} />
    </ChatFrame>
  )
})
