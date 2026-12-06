import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { SteerMessage } from './steer-message'
import { longPrompt, prompt } from './timeline-samples'
import { UserMessage } from './user-message'
import { SentSkillsVariant } from './user-message-skills-demo'

export const sentSendingFailed = defineFixture({
  render: () => (
    <ChatFrame>
      <UserMessage message={prompt} />
      <UserMessage message={{ ...prompt, text: 'Also check the CI logs.', delivery: 'sending' }} />
      <UserMessage message={{ ...prompt, text: 'And open a draft PR.', delivery: 'failed' }} />
      <UserMessage message={{ ...prompt, text: 'Skip the flaky test for now.', delivery: 'uncertain' }} />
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

/** GEN-75, wired: the Skills a message ran as pills above it; a message that is only a Skill. */
export const sentWithSkills = defineFixture({
  render: () => (
    <ChatFrame>
      <UserMessage message={{ ...prompt, text: 'Focus on the parser change.', skills: ['code-review'] }} />
      <UserMessage message={{ ...prompt, text: '', skills: ['write-tests'] }} />
      <SteerMessage
        steer={{ text: 'Check this too.', skills: ['code-review'], timeLabel: '3:54 PM', status: 'applied' }}
      />
    </ChatFrame>
  )
})

// Pending (GEN-75), for comparison, drawn by fixture support rather than the product message: B,
// a mono `/name` before the text; C, a caption under it.
export const sentWithSkillsB = defineFixture({
  render: () => (
    <ChatFrame>
      <SentSkillsVariant text="Focus on the parser change." skills={['code-review']} variant="b" />
      <SentSkillsVariant text="" skills={['write-tests']} variant="b" />
    </ChatFrame>
  )
})
export const sentWithSkillsC = defineFixture({
  render: () => (
    <ChatFrame>
      <SentSkillsVariant text="Focus on the parser change." skills={['code-review']} variant="c" />
      <SentSkillsVariant text="" skills={['write-tests']} variant="c" />
    </ChatFrame>
  )
})

/**
 * Guidance sent into a running Turn, as it reads among that Turn's work: sending, applied, refused
 * with the provider's reason and unconfirmed. The composer draws no receipt for it (2026-11-27).
 */
export const steerDelivery = defineFixture({
  render: () => (
    <ChatFrame>
      <SteerMessage steer={{ text: 'Focus on the public API first.', timeLabel: '3:54 PM', status: 'submitting' }} />
      <SteerMessage steer={{ text: 'Limit the work to the current file.', timeLabel: '3:54 PM', status: 'applied' }} />
      <SteerMessage
        steer={{
          text: 'Apply this queued guidance now',
          timeLabel: '3:55 PM',
          status: 'rejected',
          reason: 'Codex refused the steer: scripted steer refused'
        }}
      />
      <SteerMessage
        steer={{
          text: 'Skip the flaky test for now.',
          timeLabel: '3:56 PM',
          status: 'uncertain',
          reason: 'No acknowledgement received. The queued message is retained.'
        }}
      />
    </ChatFrame>
  )
})
