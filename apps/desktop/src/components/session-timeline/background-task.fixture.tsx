// Pending GEN-250 composites (not approved): background tasks in the conversation and a Turn the
// provider began by itself, after the runtime spec (docs/specs/provider-runtime-lifetime.md).
// Running tasks also show in the sidebar row and the Session popover, not above the composer.
import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { BackgroundTaskEndLine, BackgroundTaskRow } from './background-task-row'
import {
  devAnswer,
  devPrompt,
  devRun,
  followUpAnswer,
  followUpLiveWork,
  followUpWork,
  originLines,
  tasks
} from './background-task-samples'
import type { BackgroundTaskView } from './background-task-view'
import { ToolRun } from './tool-run'
import { TurnWorkingLine } from './turn-activity-line'
import { TurnChangesLine } from './turn-changes-line'
import { SessionTurn } from './session-turn'
import { UserMessage } from './user-message'

const noop = () => undefined

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

const Row = ({ task, open }: { task: BackgroundTaskView; open?: boolean }) => (
  <BackgroundTaskRow task={task} onStop={noop} defaultExpanded={open} />
)

/** Every state of the row: running, stopping, and each end reason of the spec. Stop shows on hover and focus. */
export const rowStates = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Running">
        <Row task={tasks.running} />
        <Row task={tasks.agentRunning} />
      </Labeled>
      <Labeled name="Stopping, then a stop the provider did not confirm">
        <Row task={tasks.stopping} />
        <Row task={tasks.stopUnconfirmed} />
      </Labeled>
      <Labeled name="Ended">
        <Row task={tasks.exitedClean} />
        <Row task={tasks.exitedFailed} />
        <Row task={tasks.stopped} />
        <Row task={tasks.closed} />
        <Row task={tasks.lost} />
        <Row task={tasks.unknown} />
        <Row task={tasks.agentFinished} />
      </Labeled>
    </ChatFrame>
  )
})

/** Opened to the output tail in the approved well, as a tool row opens. */
export const rowOpened = defineFixture({
  render: () => (
    <ChatFrame>
      <Row task={tasks.running} open />
      <Row task={tasks.exitedFailed} open />
    </ChatFrame>
  )
})

function DevTurn({ task, expanded }: { task: BackgroundTaskView; expanded?: boolean }) {
  const running = task.state !== 'ended'
  const row = <Row task={task} />
  return (
    <SessionTurn
      user={<UserMessage message={devPrompt} />}
      bar={originLines.devSettled}
      work={
        <>
          <ToolRun run={devRun} />
          {running ? null : row}
        </>
      }
      // While it runs the task stays in view under a folded Turn; once ended it folds with the work.
      kept={running ? row : undefined}
      answer={<AssistantMessage message={devAnswer} showControls />}
      defaultExpanded={expanded}
    />
  )
}

/** The Turn settled and folded while the server it started keeps running: the row stays in view. */
export const turnFoldedTaskRunning = defineFixture({
  render: () => (
    <ChatFrame>
      <DevTurn task={tasks.running} />
    </ChatFrame>
  )
})

/** The task ended after its Turn settled: its row folds with the work, and a line says it ended. */
export const taskEnded = defineFixture({
  render: () => (
    <ChatFrame>
      <DevTurn task={tasks.exitedFailed} />
      <BackgroundTaskEndLine task={tasks.exitedFailed} />
    </ChatFrame>
  )
})

/** A Turn the provider began after the server exited: the end line stands where a message would. */
export const providerOriginWorking = defineFixture({
  render: () => (
    <ChatFrame>
      <DevTurn task={tasks.exitedFailed} />
      <SessionTurn
        user={<BackgroundTaskEndLine task={tasks.exitedFailed} />}
        bar={originLines.working}
        work={
          <>
            <ToolRun run={followUpLiveWork} />
            <TurnWorkingLine />
          </>
        }
      />
    </ChatFrame>
  )
})

export const providerOriginSettled = defineFixture({
  render: () => (
    <ChatFrame>
      <DevTurn task={tasks.exitedFailed} />
      <SessionTurn
        user={<BackgroundTaskEndLine task={tasks.exitedFailed} />}
        bar={originLines.settled}
        work={<ToolRun run={followUpWork} />}
        answer={<AssistantMessage message={followUpAnswer} showControls />}
        changes={
          <TurnChangesLine
            changes={{ files: [{ path: 'src/pty/reader.ts', change: 'modified', additions: 1, deletions: 1 }] }}
            onOpen={noop}
          />
        }
      />
    </ChatFrame>
  )
})

/** The end line for each way a task can end, then opened to the output the provider got. */
export const endLines = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col">
        <BackgroundTaskEndLine task={tasks.exitedClean} />
        <BackgroundTaskEndLine task={tasks.exitedFailed} />
        <BackgroundTaskEndLine task={tasks.stopped} />
        <BackgroundTaskEndLine task={tasks.closed} />
        <BackgroundTaskEndLine task={tasks.lost} />
        <BackgroundTaskEndLine task={tasks.unknown} />
        <BackgroundTaskEndLine task={tasks.agentFinished} />
      </div>
      <BackgroundTaskEndLine task={tasks.exitedFailed} defaultExpanded />
    </ChatFrame>
  )
})
