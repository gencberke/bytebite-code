// Pending GEN-250 composites (not approved): background tasks in the timeline and a Turn the
// provider began by itself, after the runtime spec (docs/specs/provider-runtime-lifetime.md).
import type { ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { BackgroundTaskRow, ProviderOriginNotice } from './background-task-row'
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
import { PendingTurn } from './turn-line'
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

/** Every state of the row: running, stopping, and each end reason of the spec. */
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

export const rowOpened = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Running, opened to its latest output">
        <Row task={tasks.running} open />
      </Labeled>
      <Labeled name="Exited with code 1, opened; earlier output was dropped">
        <Row task={tasks.exitedFailed} open />
      </Labeled>
    </ChatFrame>
  )
})

function DevTurn({ task, expanded }: { task: BackgroundTaskView; expanded?: boolean }) {
  const running = task.state !== 'ended'
  const row = <Row task={task} />
  return (
    <PendingTurn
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

/** The task ended after its Turn settled: it folds with the work, and opening the Turn shows its end. */
export const turnFoldedTaskEnded = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Folded">
        <DevTurn task={tasks.exitedFailed} />
      </Labeled>
      <Labeled name="Opened">
        <DevTurn task={tasks.exitedFailed} expanded />
      </Labeled>
    </ChatFrame>
  )
})

/** A Turn the provider began after the server exited: no user message, the ended task first. */
export const providerOriginWorking = defineFixture({
  render: () => (
    <ChatFrame>
      <DevTurn task={tasks.exitedFailed} />
      <PendingTurn
        origin={<ProviderOriginNotice task={tasks.exitedFailed} />}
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
      <PendingTurn
        origin={<ProviderOriginNotice task={tasks.exitedFailed} />}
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

/** The notice's sentence for each way a task can end, and opened to the output the provider got. */
export const providerOriginNotices = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col">
        <ProviderOriginNotice task={tasks.exitedClean} />
        <ProviderOriginNotice task={tasks.exitedFailed} />
        <ProviderOriginNotice task={tasks.stopped} />
        <ProviderOriginNotice task={tasks.lost} />
        <ProviderOriginNotice task={tasks.unknown} />
        <ProviderOriginNotice task={tasks.agentFinished} />
      </div>
      <Labeled name="Opened">
        <ProviderOriginNotice task={tasks.exitedFailed} defaultExpanded />
      </Labeled>
    </ChatFrame>
  )
})
