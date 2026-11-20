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

// Pending GEN-23 native comparison for an active queue row whose input cannot steer the Turn.
export const queuedAttachment = defineFixture({
  render: () => (
    <ChatFrame>
      <WorkControlDock
        view={{
          messages: [
            {
              id: 'queued-image',
              text: 'Follow up with the queued image',
              settingsLabel: 'GPT-6 Luna · medium · Workspace write',
              attachments: [{ id: 'image', name: 'queued.png', kind: 'image', status: 'ready' }]
            }
          ],
          canSteer: true,
          active: true,
          stopVisible: false
        }}
        onInspectAttachment={() => {}}
        {...actions}
      />
    </ChatFrame>
  )
})
