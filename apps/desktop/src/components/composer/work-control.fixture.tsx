import { useLayoutEffect, useRef, type ReactNode } from 'react'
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
              steerUnavailable: "Messages with attachments can't steer.",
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
// GEN-172: Enter on a draft a working Turn cannot queue says why beside the draft; the draft and
// Stop stay, and hovering Stop shows the same reason. The fixture presses Enter once, as the user did.
function AfterEnter({ children }: { children: ReactNode }) {
  const frame = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    frame.current
      ?.querySelector('textarea')
      ?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
  }, [])
  return <div ref={frame}>{children}</div>
}
export const queueUnavailable = defineFixture({
  render: () => (
    <ChatFrame>
      <AfterEnter>
        <ComposerDemo
          turn="working"
          draft="Run the slow tests too"
          disabledReason="Provider model catalog is unavailable."
        />
      </AfterEnter>
    </ChatFrame>
  )
})
// GEN-285: Stop was clicked and the engine has not reported it yet. Stop shows the spinner and takes
// no second click; the draft stays.
export const stopRequested = defineFixture({
  render: () => (
    <ChatFrame>
      <ComposerDemo turn="stopping" draft="Run the slow tests too" />
    </ChatFrame>
  )
})
