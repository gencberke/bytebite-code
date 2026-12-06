// Pending GEN-68 design: a provider's own subagent as a child line in the parent's Turn, opening
// in place (the recommended variant; alternatives are in child-work-alternatives.fixture.tsx).
import type { ReactNode } from 'react'
import { ProviderMark } from '@/components/session-list/provider-mark'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { AwaitingRequestRow } from '@/components/session-requests/awaiting-request-row'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { useEffect, useRef } from 'react'
import { ChildWorkEndLine, ChildWorkGroup, ChildWorkMessage, ChildWorkNewInput, ChildWorkRow } from './child-work-row'
import {
  childApproval,
  childWork,
  exploreActivity,
  exploreText,
  parentAnswers,
  parentBars,
  parentDocsRun,
  parentPrompts,
  pingActivity,
  pingFollowUp,
  reviewActivity,
  researcherActivity,
  severalLive,
  severalSettled
} from './child-work-samples'
import type { ChildWorkView } from './child-work-view'
import type { ToolRunView } from './timeline-view'
import { childRequestTitle } from './child-work-wording'
import { SessionTurn } from './session-turn'
import { ToolRun } from './tool-run'
import { UserMessage } from './user-message'

/** A delegated child's provider, drawn as the sidebar draws a harness. */
const delegatedMark = <ProviderMark provider={{ name: 'Claude Code', mark: 'claude' }} className="text-chat-foreground-faint" />

const noop = () => undefined

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

const pingRunningActivity = <ToolRun run={pingActivity.running} defaultExpanded />
// Codex's final state message is the child's reply, shown once as its result.
const pingDoneActivity = <ToolRun run={pingActivity.done} />
const exploreRunningActivity = (
  <>
    <ToolRun run={exploreActivity.running} />
    <ChildWorkMessage text={exploreText} />
  </>
)
const exploreDoneActivity = <ToolRun run={exploreActivity.done} />

/** A live Codex Turn: the child's line where it was launched, folded and then opened to its work. */
export const running = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.codex} />}
        bar={parentBars.working}
        work={<ChildWorkRow child={childWork.pingRunning} activity={pingRunningActivity} />}
      />
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.working}
        work={<ChildWorkRow child={childWork.exploreRunning} activity={exploreRunningActivity} defaultExpanded />}
      />
    </ChatFrame>
  )
})

/** The child waits on an approval: its line says so, its work shows the request, and the shared card takes the composer's place naming the child. */
export const waitingForApproval = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.codex} />}
        bar={parentBars.waiting}
        work={
          <ChildWorkRow
            child={childWork.pingWaiting}
            defaultExpanded
            activity={
              <>
                <ToolRun run={pingActivity.waiting} />
                <AwaitingRequestRow kind="approval" title={`${childApproval.title} ${childApproval.subject}`} />
              </>
            }
          />
        }
      />
      <div className="pt-6">
        <ApprovalCard
          request={{ ...childApproval, title: childRequestTitle(childWork.pingWaiting.title, childApproval.title) }}
          onCancel={noop}
        />
      </div>
    </ChatFrame>
  )
})

/** Settled children in an opened Turn: finished with its result, failed with the reason, stopped. */
export const settled = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.codex} />}
        bar={parentBars.codexSettled}
        defaultExpanded
        work={<ChildWorkRow child={childWork.pingCompleted} activity={pingDoneActivity} defaultExpanded />}
        answer={<AssistantMessage message={parentAnswers.codex} showControls />}
      />
      <Labeled name="Failed and stopped, opened">
        <ChildWorkRow child={childWork.pingFailed} defaultExpanded />
        <ChildWorkRow child={childWork.pingStopped} defaultExpanded />
      </Labeled>
    </ChatFrame>
  )
})

/** Claude Code ran the child in the background: the Turn settled and folded, the child stays in view with Stop on hover and focus. */
export const backgroundAfterTurn = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.claudeSettled}
        work={<ToolRun run={parentDocsRun} />}
        kept={<ChildWorkRow child={childWork.exploreBackground} activity={exploreRunningActivity} onStop={noop} />}
        answer={<AssistantMessage message={parentAnswers.claude} showControls />}
      />
    </ChatFrame>
  )
})

/** The background child finished: its line folds with its Turn, and the Turn the provider began because of it starts with its end line. */
export const backgroundFinished = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.claudeSettled}
        work={
          <>
            <ChildWorkRow child={childWork.exploreCompleted} activity={exploreDoneActivity} />
            <ToolRun run={parentDocsRun} />
          </>
        }
        answer={<AssistantMessage message={parentAnswers.claude} showControls />}
      />
      <SessionTurn
        user={<ChildWorkEndLine child={childWork.exploreCompleted} activity={exploreDoneActivity} />}
        bar={parentBars.originSettled}
        work={null}
        answer={<AssistantMessage message={parentAnswers.origin} showControls />}
      />
    </ChatFrame>
  )
})

/** Antigravity reports only the child's tool calls: it runs until its Turn settles, then ends without an outcome, and says what is not reported. */
export const unavailableDetail = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.antigravity} />}
        bar={parentBars.working}
        work={
          <ChildWorkRow
            child={childWork.researcherRunning}
            activity={<ToolRun run={researcherActivity.running} />}
            defaultExpanded
          />
        }
      />
      <SessionTurn
        user={<UserMessage message={parentPrompts.antigravity} />}
        bar={parentBars.antigravitySettled}
        defaultExpanded
        work={
          <ChildWorkRow
            child={childWork.researcherEnded}
            activity={<ToolRun run={researcherActivity.done} />}
            defaultExpanded
          />
        }
        answer={<AssistantMessage message={parentAnswers.antigravity} showControls />}
      />
    </ChatFrame>
  )
})

const groupItems = (children: ChildWorkView[]) => children.map((child) => ({ child }))

/** Three children launched together: one header with the counts, open while they run; folded once settled, saying only what needs a look. */
export const severalChildren = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.several} />}
        bar={parentBars.severalWorking}
        work={<ChildWorkGroup items={groupItems(severalLive)} />}
      />
      <SessionTurn
        user={<UserMessage message={parentPrompts.several} />}
        bar={parentBars.severalSettled}
        defaultExpanded
        work={<ChildWorkGroup items={groupItems(severalSettled)} />}
        answer={<AssistantMessage message={parentAnswers.several} showControls />}
      />
    </ChatFrame>
  )
})

/** Every state of the line, folded: running, background, waiting, each settled state, and after a restart. */
export const allStates = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Running, in the background, waiting">
        <ChildWorkRow child={childWork.pingRunning} />
        <ChildWorkRow child={childWork.exploreBackground} onStop={noop} />
        <ChildWorkRow child={childWork.pingWaiting} />
        <ChildWorkRow child={childWork.exploreAsking} />
      </Labeled>
      <Labeled name="Settled">
        <ChildWorkRow child={childWork.pingCompleted} />
        <ChildWorkRow child={childWork.pingFailed} />
        <ChildWorkRow child={childWork.pingStopped} />
        <ChildWorkRow child={childWork.researcherEnded} />
      </Labeled>
      <Labeled name="Restored after a restart while it ran">
        <ChildWorkRow child={childWork.pingUnknown} defaultExpanded />
      </Labeled>
      <Labeled name="End lines before a provider-origin Turn">
        <ChildWorkEndLine child={childWork.exploreCompleted} />
        <ChildWorkEndLine
          child={{ ...childWork.exploreCompleted, state: 'failed', failure: 'Tool use limit reached.' }}
        />
        <ChildWorkEndLine child={{ ...childWork.exploreCompleted, state: 'stopped' }} />
      </Labeled>
    </ChatFrame>
  )
})

/** The same line for a delegated child on another provider (GEN-69): the provider's mark, and Open Session to reach its own conversation. */
export const delegatedChild = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.several} />}
        bar={parentBars.working}
        work={
          <ChildWorkRow
            child={childWork.delegatedReview} providerMark={delegatedMark}
            activity={<ToolRun run={reviewActivity} />}
            onOpenSession={noop}
            defaultExpanded
          />
        }
      />
    </ChatFrame>
  )
})

/** The narrowest column (460px): a long title keeps its room, the progress gives way, the state word stays. */
export const narrowColumn = defineFixture({
  render: () => (
    <div className="w-115 bg-chat-canvas px-4 py-6 text-chat-foreground">
      <div className="flex flex-col gap-1">
        <ChildWorkRow child={childWork.pingLongNarrow} />
        <ChildWorkRow child={childWork.delegatedLongNarrow} providerMark={delegatedMark} onOpenSession={noop} />
        <ChildWorkRow child={childWork.exploreBackground} onStop={noop} />
        <ChildWorkGroup items={groupItems(severalLive)} />
        <ChildWorkGroup items={groupItems(severalSettled)} defaultExpanded />
      </div>
    </div>
  )
})

/** Stop on a background child: stopping leaves nothing to press; a stop the provider did not confirm can be sent again. */
export const stopping = defineFixture({
  render: () => (
    <ChatFrame>
      <ChildWorkRow child={childWork.exploreBackground} onStop={noop} />
      <ChildWorkRow child={childWork.exploreStopping} onStop={noop} />
      <ChildWorkRow child={childWork.exploreStopUnconfirmed} onStop={noop} />
    </ChatFrame>
  )
})

/** The Stop action as hover and keyboard focus show it, in the meta's place; and Open Session on a delegated child. */
export const actionsFocused = defineFixture({
  render: () => <FocusedActions />
})

function FocusedActions() {
  const frame = useRef<HTMLDivElement>(null)
  useEffect(() => {
    frame.current?.querySelector<HTMLButtonElement>('[data-child-id="explore"] button[aria-label^="Stop"]')?.focus()
  }, [])
  return (
    <ChatFrame>
      <div ref={frame} className="flex flex-col gap-6">
        <ChildWorkRow child={childWork.exploreBackground} onStop={noop} />
        <ChildWorkRow child={childWork.delegatedReview} providerMark={delegatedMark} onOpenSession={noop} />
      </div>
    </ChatFrame>
  )
}

/** A settled child the parent gave new work: its earlier work and result stay above the new round. */
export const reopenedWithNewWork = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.codex} />}
        bar={parentBars.working}
        work={
          <ChildWorkRow
            child={childWork.pingReopened}
            defaultExpanded
            activity={
              <>
                <ToolRun run={pingActivity.done} />
                <ChildWorkMessage text={childWork.pingCompleted.result} />
                <ChildWorkNewInput text={pingFollowUp.input} />
                <ToolRun run={pingFollowUp.run} />
              </>
            }
          />
        }
      />
    </ChatFrame>
  )
})

/** A child launched from inside a child: its line sits in its parent child's work. */
export const nestedChild = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.working}
        work={
          <ChildWorkRow
            child={childWork.exploreRunning}
            defaultExpanded
            activity={
              <>
                <ToolRun run={exploreActivity.running} />
                <ChildWorkRow child={childWork.exploreNested} defaultExpanded />
                <ChildWorkMessage text={exploreText} />
              </>
            }
          />
        }
      />
    </ChatFrame>
  )
})

const engineActivity = {
  summary: 'Read 1 file, reading a file',
  live: true,
  calls: [
    { id: 'e1', kind: 'read', verb: 'Read', target: 'src/session.rs', status: 'succeeded' },
    { id: 'e2', kind: 'read', verb: 'Reading', target: 'src/turn.rs', status: 'running' }
  ]
} satisfies ToolRunView

/** A group with one child opened to its work. */
export const groupOneOpened = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.several} />}
        bar={parentBars.severalWorking}
        work={
          <ChildWorkGroup
            items={severalLive.map((child) =>
              child.id === 'engine'
                ? { child, defaultExpanded: true, activity: <ToolRun run={engineActivity} /> }
                : { child }
            )}
          />
        }
      />
    </ChatFrame>
  )
})

/** The child asks a question: the question's mark and word, not the approval shield. */
export const awaitingAnswer = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.waiting}
        work={
          <ChildWorkRow
            child={childWork.exploreAsking}
            defaultExpanded
            activity={
              <>
                <ToolRun run={exploreActivity.done} />
                <AwaitingRequestRow kind="question" title="Should I include the test helpers in the search?" />
              </>
            }
          />
        }
      />
    </ChatFrame>
  )
})

/** A child restored after a restart while it ran: end not reported, and why. */
export const restoredAfterRestart = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.codex} />}
        bar={{ status: 'interrupted', durationLabel: '58s' }}
        defaultExpanded
        work={
          <ChildWorkRow
            child={childWork.pingUnknown}
            activity={<ToolRun run={pingActivity.running} />}
            defaultExpanded
          />
        }
      />
    </ChatFrame>
  )
})
