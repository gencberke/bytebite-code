import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { ConversationArtifacts } from './conversation-artifacts'
import { TurnActivityLine } from './turn-activity-line'
import { completedArtifacts, unavailableUsage } from './conversation-artifacts-samples'

// Pending owner review. These are new references, never replacements for existing fixtures.
export const finalizing = defineFixture({
  render: () => (
    <ChatFrame>
      <ConversationArtifacts {...completedArtifacts} />
      <TurnActivityLine label="Finalizing changes…" />
    </ChatFrame>
  )
})
export const usageUnavailable = defineFixture({
  render: () => (
    <ChatFrame>
      <ConversationArtifacts {...unavailableUsage} />
    </ChatFrame>
  )
})
