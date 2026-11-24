// Pending GEN-250 composites (not approved): a Session's background work while no Turn is active,
// and a queued message held for it. The strip on the composer is recommended; the line at the
// timeline's end is the alternative. Approved composer and queue fixtures keep their states.
import type { ReactNode } from 'react'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { BackgroundTaskRow } from '@/components/session-timeline/background-task-row'
import { devAnswer, devPrompt, devRun, originLines, tasks } from '@/components/session-timeline/background-task-samples'
import type { BackgroundTaskView } from '@/components/session-timeline/background-task-view'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { PendingTurn } from '@/components/session-timeline/turn-line'
import { UserMessage } from '@/components/session-timeline/user-message'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { BackgroundWorkLine, BackgroundWorkStrip } from './background-work-strip'
import { ComposerDemo } from './composer-demo'
import { HeldQueuedMessages } from './held-queued-messages'

const actions = { onOpenTasks() {}, onStop() {} }

const several: BackgroundTaskView[] = [tasks.testsRunning, tasks.running, tasks.agentRunning]

/** The dock above the composer: its items stack with a gap; a tray takes the gap back. */
function Dock({ children }: { children?: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      {children}
      <ComposerDemo />
    </div>
  )
}

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

/** The settled Turn that started the server, folded, with the server's row kept in view. */
function SettledDevTurn() {
  return (
    <PendingTurn
      user={<UserMessage message={devPrompt} />}
      bar={originLines.devSettled}
      work={<ToolRun run={devRun} />}
      kept={<BackgroundTaskRow task={tasks.running} onStop={() => {}} />}
      answer={<AssistantMessage message={devAnswer} showControls />}
    />
  )
}

// ---------------------------------------------------------------------------------------------
// Recommended: a strip docked on the composer

export const stripOneTask = defineFixture({
  render: () => (
    <ChatFrame>
      <SettledDevTurn />
      <Dock>
        <BackgroundWorkStrip tasks={[tasks.running]} {...actions} />
      </Dock>
    </ChatFrame>
  )
})

export const stripStopping = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Stopping">
        <Dock>
          <BackgroundWorkStrip tasks={[tasks.stopping]} {...actions} />
        </Dock>
      </Labeled>
      <Labeled name="Stop not confirmed after 5 seconds: Stop can be sent again">
        <Dock>
          <BackgroundWorkStrip tasks={[tasks.stopUnconfirmed]} {...actions} />
        </Dock>
      </Labeled>
    </ChatFrame>
  )
})

export const stripSeveralFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <Dock>
        <BackgroundWorkStrip tasks={several} {...actions} />
      </Dock>
    </ChatFrame>
  )
})

export const stripSeveralOpen = defineFixture({
  render: () => (
    <ChatFrame>
      <Dock>
        <BackgroundWorkStrip tasks={several} defaultExpanded {...actions} />
      </Dock>
    </ChatFrame>
  )
})

export const stripAgent = defineFixture({
  render: () => (
    <ChatFrame>
      <Dock>
        <BackgroundWorkStrip tasks={[tasks.agentRunning]} {...actions} />
      </Dock>
    </ChatFrame>
  )
})

// ---------------------------------------------------------------------------------------------
// Alternative: a line at the end of the timeline

export const lineAlternative = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="One task">
        <SettledDevTurn />
        <BackgroundWorkLine tasks={[tasks.running]} {...actions} />
      </Labeled>
      <Labeled name="Several tasks">
        <BackgroundWorkLine tasks={several} {...actions} />
      </Labeled>
      <Labeled name="An agent">
        <BackgroundWorkLine tasks={[tasks.agentRunning]} {...actions} />
      </Labeled>
      <Dock />
    </ChatFrame>
  )
})

// ---------------------------------------------------------------------------------------------
// A queued message held for background tasks

export const heldMessage = defineFixture({
  render: () => (
    <ChatFrame>
      <SettledDevTurn />
      <Dock>
        <BackgroundWorkStrip tasks={[tasks.running]} {...actions} />
        <HeldQueuedMessages
          messages={[
            {
              id: 'held',
              text: 'Review the reader change before the server restarts.',
              settingsLabel: 'Opus 5.5 · high · Ask'
            }
          ]}
          reason="Claude Code needs a restart."
          onStopTasksAndSend={() => {}}
          onDelete={() => {}}
        />
      </Dock>
    </ChatFrame>
  )
})
