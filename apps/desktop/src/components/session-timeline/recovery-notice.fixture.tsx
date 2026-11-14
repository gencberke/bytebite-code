import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { PresentationClock } from '@/lib/presentation-clock'
import { RecoveryNotice } from './recovery-notice'
const clock = { now: () => 0, subscribe: () => () => {} }
const actions = { onContinue() {}, onCancel() {} }
// Pending J06 connection states; existing interrupted-Turn fixtures are preserved.
export const manual = defineFixture({
  render: () => (
    <ChatFrame>
      <RecoveryNotice
        view={{
          reason: 'Completed messages were saved. Continue when ready; pending requests are closed.',
          canContinue: true
        }}
        {...actions}
      />
    </ChatFrame>
  )
})
export const blockedCountdown = defineFixture({
  render: () => (
    <PresentationClock.Provider value={clock}>
      <ChatFrame>
        <RecoveryNotice
          view={{
            reason: 'Provider is unavailable; saved history remains readable.',
            canContinue: false,
            autoContinueAt: 10000
          }}
          {...actions}
        />
      </ChatFrame>
    </PresentationClock.Provider>
  )
})
