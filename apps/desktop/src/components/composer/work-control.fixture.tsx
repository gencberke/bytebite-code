import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { ComposerDemo } from './composer-demo'
import { QueueTray } from './work-control-dock'
import type { WorkControlView } from './work-control-view'
import { pausedQueue } from './work-control-samples'
const actions = { onResume() {}, onDelete() {}, onSteer() {} }
// The queue tray sits on the composer, so it is drawn with one.
const OnComposer = ({ view, inspect }: { view: WorkControlView; inspect?: boolean }) => (
  <div className="flex flex-col gap-2">
    <QueueTray view={view} onInspectAttachment={inspect ? () => {} : undefined} {...actions} />
    <ComposerDemo turn={view.active ? 'working' : 'idle'} />
  </div>
)
// Pending M1 designs. Existing queue fixtures are preserved.
export const paused = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={pausedQueue} />
    </ChatFrame>
  )
})
// Pending GEN-23 native comparison for an active queue row whose input cannot steer the Turn.
export const queuedAttachment = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer
        inspect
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
          active: true
        }}
      />
    </ChatFrame>
  )
})
