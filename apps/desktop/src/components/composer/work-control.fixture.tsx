import { ComposerTray } from './composer-tray'
import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { ChatFrame } from '@/fixtures/chat-frame'
import { ComposerDemo, FixedModelPicker } from './composer-demo'
import { QueuedMessages } from './queued-messages'
import { QueueTray } from './work-control-dock'
import type { WorkControlView } from './work-control-view'
import { CardComposer } from './card-composer'
import type { QueuedMessageView } from './composer-view'
import {
  pausedQueue,
  queuedInsteadOfSteer,
  queuedMany,
  queuedThree,
  queuedTurnNotReady,
  queuedWithAttachments
} from './work-control-samples'
const actions = { onResume: async () => true, onDelete() {}, onSteer() {}, onEdit() {} }
// The queue tray sits on the composer, so it is drawn with one.
const OnComposer = ({
  view,
  inspect,
  collapsed
}: {
  view: WorkControlView
  inspect?: boolean
  collapsed?: boolean
}) => {
  const [isCollapsed, setCollapsed] = useState(!!collapsed)
  return (
    <div className="flex flex-col gap-2">
      <ComposerTray>
        <QueueTray
          view={view}
          onInspectAttachment={inspect ? () => {} : undefined}
          collapsed={isCollapsed}
          onCollapsedChange={setCollapsed}
          {...actions}
        />
      </ComposerTray>
      <ComposerDemo turn={view.active ? 'working' : 'idle'} />
    </div>
  )
}
const working = (messages: QueuedMessageView[]): WorkControlView => ({ messages, canSteer: true, active: true })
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
// GEN-285: Stop was clicked and the engine has not reported it yet. Stop shows the wait mark and takes
// no second click; the draft stays.
export const stopRequested = defineFixture({
  render: () => (
    <ChatFrame>
      <ComposerDemo turn="stopping" draft="Run the slow tests too" />
    </ChatFrame>
  )
})

// GEN-294 pending designs: the queue as rows of their own above the composer, folding to its count
// and next message. GEN-292 and GEN-293 states sit in the same tray.
export const queueOne = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={working(queuedThree.slice(0, 1))} />
    </ChatFrame>
  )
})
export const queueThree = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={working(queuedThree)} />
    </ChatFrame>
  )
})
/** GEN-75: queued messages keep the Skills chosen for them, as pills; one is only a Skill. */
export const queueSkills = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer
        view={working([
          {
            id: 'skill-text',
            text: 'Focus on the parser change.',
            skills: [{ id: 'code-review', label: 'code-review' }],
            settingsLabel: 'GPT-6 Luna · Medium'
          },
          { id: 'skill-only', text: '', skills: [{ id: 'write-tests', label: 'write-tests' }] }
        ])}
      />
    </ChatFrame>
  )
})
/** More than fit: the list keeps its height and scrolls. */
export const queueMany = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={working(queuedMany)} />
    </ChatFrame>
  )
})
export const queueCollapsed = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={working(queuedMany)} collapsed />
    </ChatFrame>
  )
})
export const queueThumbnails = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer inspect view={working(queuedWithAttachments)} />
    </ChatFrame>
  )
})
/** GEN-292: with Steer chosen, a Claude Code Session queues on Enter and the row says why. */
export const queueInsteadOfSteer = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={{ messages: queuedInsteadOfSteer, canSteer: false, active: true }} />
    </ChatFrame>
  )
})
/** GEN-292: a Codex Turn not ready to take guidance; Steer stays, disabled, and says why. */
export const queueSteerNotReady = defineFixture({
  render: () => (
    <ChatFrame>
      <OnComposer view={working(queuedTurnNotReady)} />
    </ChatFrame>
  )
})
/** GEN-293: the second message is loaded into the composer; Enter saves, Escape or Cancel ends. */
export const queueEditing = defineFixture({
  render: () => {
    const Editing = () => {
      const [draft, setDraft] = useState(queuedThree[1]!.text)
      const editing = { id: 'q2', onCancel() {} }
      return (
        <div className="flex flex-col gap-2">
          <ComposerTray>
            <QueueTray view={working(queuedThree)} editing={editing} {...actions} />
          </ComposerTray>
          <CardComposer
            model={<FixedModelPicker />}
            draft={draft}
            onDraftChange={setDraft}
            turn="working"
            sendMode="save"
            editing={editing}
            onSend={() => {}}
            onStop={() => {}}
          />
        </div>
      )
    }
    return (
      <ChatFrame>
        <Editing />
      </ChatFrame>
    )
  }
})
/** GEN-75: a queued message with a Skill loaded into the composer; its pill can be removed there. */
export const queueEditingSkills = defineFixture({
  render: () => {
    const Editing = () => {
      const [draft, setDraft] = useState(queuedThree[1]!.text)
      const [skills, setSkills] = useState([{ id: 'code-review', label: 'code-review' }])
      const editing = { id: 'q2', onCancel() {} }
      const messages = queuedThree.map((message) => (message.id === 'q2' ? { ...message, skills } : message))
      return (
        <div className="flex flex-col gap-2">
          <ComposerTray>
            <QueueTray view={working(messages)} editing={editing} {...actions} />
          </ComposerTray>
          <CardComposer
            model={<FixedModelPicker />}
            draft={draft}
            onDraftChange={setDraft}
            turn="working"
            sendMode="save"
            editing={editing}
            skills={skills}
            onRemoveSkill={(id) => setSkills((current) => current.filter((skill) => skill.id !== id))}
            onSend={() => {}}
            onStop={() => {}}
          />
        </div>
      )
    }
    return (
      <ChatFrame>
        <Editing />
      </ChatFrame>
    )
  }
})
/** Resume was accepted and the head met the same obstacle: the tray says it was tried just now. */
export const resumeTriedAgain = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-2">
        <ComposerTray>
          <QueuedMessages
            messages={queuedThree.slice(0, 1)}
            canSteer={false}
            onSteer={() => {}}
            onDelete={() => {}}
            paused={{
              reason: 'The provider conversation was not confirmed',
              pausedAgain: true,
              onResume: () => {}
            }}
          />
        </ComposerTray>
        <ComposerDemo />
      </div>
    </ChatFrame>
  )
})
/** Resume was accepted; the queue has not moved yet. */
export const resuming = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-2">
        <ComposerTray>
          <QueuedMessages
            messages={queuedThree.slice(0, 1)}
            canSteer={false}
            onSteer={() => {}}
            onDelete={() => {}}
            paused={{ reason: 'Work was stopped. Accepted messages stay queued.', resuming: true, onResume: () => {} }}
          />
        </ComposerTray>
        <ComposerDemo />
      </div>
    </ChatFrame>
  )
})
