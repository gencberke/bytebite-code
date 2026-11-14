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
