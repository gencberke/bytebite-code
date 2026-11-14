import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { WorkspaceSessionNotice } from './workspace-session-notice'
import { pendingTitle, fallbackTitle } from './workspace-session-samples'
// Pending owner review; title generation never blocks the first Turn.
export const generating = defineFixture({
  render: () => (
    <ChatFrame>
      <WorkspaceSessionNotice {...pendingTitle} />
    </ChatFrame>
  )
})
export const unavailable = defineFixture({
  render: () => (
    <ChatFrame>
      <WorkspaceSessionNotice {...fallbackTitle} />
    </ChatFrame>
  )
})
