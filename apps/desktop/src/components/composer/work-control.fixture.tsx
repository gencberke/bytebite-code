import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { WorkControlDock } from './work-control-dock'
import { pausedQueue, uncertainGuidance } from './work-control-samples'
const actions = { onResume() {}, onDelete() {}, onSteer() {}, onStop() {} }
// Pending M1 designs. Existing queue fixtures are preserved.
export const paused = defineFixture({
  render: () => (
    <ChatFrame>
      <WorkControlDock view={pausedQueue} {...actions} />
    </ChatFrame>
  )
})
export const uncertain = defineFixture({
  render: () => (
    <ChatFrame>
      <WorkControlDock view={uncertainGuidance} {...actions} />
    </ChatFrame>
  )
})

const steeringReceipt = (status: 'applied' | 'rejected', reason?: string) =>
  defineFixture({
    render: () => (
      <ChatFrame>
        <WorkControlDock
          view={{
            messages: [],
            canSteer: true,
            active: true,
            stopVisible: false,
            steer: { text: 'Apply this queued guidance now', status, reason }
          }}
          {...actions}
        />
      </ChatFrame>
    )
  })

export const applied = steeringReceipt('applied')
export const rejected = steeringReceipt('rejected', 'Codex refused the steer: scripted steer refused')
