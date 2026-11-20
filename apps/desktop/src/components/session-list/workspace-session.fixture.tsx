import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { WorkspaceSessionNotice } from './workspace-session-notice'
import { pendingTitle, fallbackTitle } from './workspace-session-samples'

export const managed = defineFixture({
  render: () => (
    <ChatFrame>
      <WorkspaceSessionNotice workspace="/managed/workspaces/session-12" />
    </ChatFrame>
  )
})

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
