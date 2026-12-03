// Design (pending proposal, GEN-289; not approved, nothing wired into the app): the conversation,
// the work dock and the composer of the floating layout, after the owner's reference. The Turns
// read directly on the art (`PlainFlow`), what waits for the user floats above the composer as
// one frosted stack (`FloatingDock`), and the composer is one bar (Attach, the draft, Send) with
// one line under it: the model, the work mode as its glyph and the context ring, from its start
// (`FloatingComposer`, owner 2026-12-02). Today's approved fixtures render as before.
import { draftImages, multilineDraft, queuedMessages as queuedSamples } from '@/components/composer/composer-samples'
import type { FloatingComposerDemoProps } from '@/components/composer/floating-composer-demo'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { QuestionCard } from '@/components/session-requests/question-card'
import { colorQuestion, editApproval, scopeQuestion } from '@/components/session-requests/request-samples'
import { AssistantMessage } from '@/components/session-timeline/assistant-message'
import { DockedTaskList } from '@/components/session-timeline/docked-task-list'
import { PlainFlow } from '@/components/session-timeline/plain-flow'
import { ReasoningRow } from '@/components/session-timeline/reasoning-row'
import { SessionTurn } from '@/components/session-timeline/session-turn'
import {
  answer,
  bars,
  interimReply,
  liveRun,
  longPrompt,
  prompt,
  reasoning,
  richAnswer,
  settledRun,
  taskList
} from '@/components/session-timeline/timeline-samples'
import { ToolRun } from '@/components/session-timeline/tool-run'
import { UserMessage } from '@/components/session-timeline/user-message'
import type { UserMessageView } from '@/components/session-timeline/timeline-view'
import { FloatingDock } from '@/components/session-view/floating-dock'
import { defineFixture } from '@/fixtures/define-fixture'
import type { ReactNode } from 'react'
import { FloatingScreenDemo, noop, ScreenTurnChangesLine } from './floating-screen-demo'

const editPrompt: UserMessageView = {
  text: 'Add a backpressure test with a slow reader, then run the engine tests.',
  timeLabel: '2:16 PM',
  delivery: 'sent'
}

const settledFirst = (
  <SessionTurn
    user={<UserMessage message={prompt} />}
    bar={bars.completed}
    work={
      <>
        <ReasoningRow reasoning={reasoning} />
        <AssistantMessage message={interimReply} />
        <ToolRun run={settledRun} />
      </>
    }
    answer={<AssistantMessage message={answer} />}
  />
)

const settledSecond = (
  <SessionTurn
    user={<UserMessage message={longPrompt} />}
    bar={bars.completed}
    work={<ToolRun run={settledRun} />}
    answer={<AssistantMessage message={richAnswer} showControls />}
    changes={<ScreenTurnChangesLine />}
  />
)

/** A Turn at work: its line breathes, and its reasoning, words and live run show as they come. */
function WorkingTurn({ waiting }: { waiting?: ReactNode }) {
  return (
    <SessionTurn
      user={<UserMessage message={editPrompt} />}
      bar={bars.working}
      work={
        <>
          <ReasoningRow reasoning={reasoning} />
          <AssistantMessage message={interimReply} />
          <ToolRun run={liveRun} />
          {waiting}
        </>
      }
    />
  )
}

function Screen({
  turns,
  dock,
  composer,
  width,
  sidePanel = false
}: {
  turns: ReactNode
  dock?: ReactNode
  composer?: FloatingComposerDemoProps
  width?: 'narrow'
  sidePanel?: boolean
}) {
  return (
    <FloatingScreenDemo
      detail={width === 'narrow' ? false : undefined}
      sidePanel={sidePanel ? 'changes' : undefined}
      timeline={<PlainFlow>{turns}</PlainFlow>}
      dock={dock ? <FloatingDock>{dock}</FloatingDock> : undefined}
      composer={composer}
    />
  )
}

const atWork = { turn: 'working', canSteer: true } satisfies FloatingComposerDemoProps

/** Two settled Turns on the art; the composer idle and empty. */
export const settledSession = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledFirst}
          {settledSecond}
        </>
      }
    />
  )
})

/** A Turn at work: "Working for 12s" breathes over its live run; the bar holds Stop and queues. */
export const working = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledSecond}
          <WorkingTurn />
        </>
      }
      composer={atWork}
    />
  )
})

/** The Turn waits on an edit approval: the card and the task tray float above the bar as one stack. */
export const workingWithPendingApproval = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledSecond}
          <WorkingTurn waiting={<AwaitingRequestRow kind="approval" title="Allow edit? src/a.ts" />} />
        </>
      }
      dock={
        <>
          <ApprovalCard request={editApproval} onChoose={noop} onCancel={noop} />
          <DockedTaskList list={taskList} />
        </>
      }
      composer={atWork}
    />
  )
})

/** The agent asks two questions; the card takes the stack's top. */
export const question = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledSecond}
          <WorkingTurn
            waiting={<AwaitingRequestRow kind="question" title="Which of the three colors should I use?" />}
          />
        </>
      }
      dock={<QuestionCard questions={[colorQuestion, scopeQuestion]} onSubmit={noop} onCancel={noop} />}
      composer={atWork}
    />
  )
})

/** Two messages wait for the running Turn; each can steer it or be deleted. */
export const queuedMessages = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledSecond}
          <WorkingTurn />
        </>
      }
      composer={{ ...atWork, queued: queuedSamples }}
    />
  )
})

/** A draft of several lines: the bar grows, Attach and Send stay on its bottom row. */
export const longDraft = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledFirst}
          {settledSecond}
        </>
      }
      composer={{ draft: multilineDraft }}
    />
  )
})

/** Images and a skill above the draft, on the text's leading edge. */
export const draftWithAttachments = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledFirst}
          {settledSecond}
        </>
      }
      composer={{
        draft: 'Compare these three against the composer in the reference.',
        attachments: draftImages,
        skills: [{ id: 'code-review', label: 'Code Review' }]
      }}
    />
  )
})

/** A narrower window without the detail column, while a Turn works. */
export const narrowWindow = defineFixture({
  width: 1100,
  render: () => (
    <Screen
      width="narrow"
      turns={
        <>
          {settledSecond}
          <WorkingTurn />
        </>
      }
      composer={atWork}
    />
  )
})

/** The same window with Changes open: the conversation narrows and the chips drop to their icons. */
export const narrowWithChanges = defineFixture({
  width: 1100,
  render: () => (
    <Screen
      width="narrow"
      sidePanel
      turns={
        <>
          {settledSecond}
          <WorkingTurn />
        </>
      }
      composer={atWork}
    />
  )
})

/** Full access: the mode's own glyph in the warning tone, as today's picker marks it. */
export const fullAccessMode = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledFirst}
          {settledSecond}
        </>
      }
      composer={{ modeId: 'full' }}
    />
  )
})

/** The work mode's glyph opens today's menu, with every mode's name and description. */
export const workModeMenu = defineFixture({
  width: 1440,
  render: () => (
    <Screen
      turns={
        <>
          {settledFirst}
          {settledSecond}
        </>
      }
      composer={{ open: 'modes' }}
    />
  )
})
