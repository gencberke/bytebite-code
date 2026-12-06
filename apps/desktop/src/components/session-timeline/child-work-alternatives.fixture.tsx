// Pending GEN-68 alternatives to the recommended child line (child-work.fixture.tsx), in the
// same states and data so the three can be compared state by state.
import type { ReactNode } from 'react'
import { ApprovalCard } from '@/components/session-requests/approval-card'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import {
  ChildWorkCard,
  ChildWorkCards,
  ChildWorkConversation,
  ChildWorkLink,
  ChildWorkLinkGroup
} from './child-work-alternatives'
import { ChildWorkMessage } from './child-work-row'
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
  researcherActivity,
  severalLive,
  severalSettled
} from './child-work-samples'
import { childRequestTitle } from './child-work-wording'
import { SessionTurn } from './session-turn'
import { ToolRun } from './tool-run'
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

const exploreLive = (
  <>
    <ToolRun run={exploreActivity.running} />
    <ChildWorkMessage text={exploreText} />
  </>
)

/** B: every state as a card: running (work shown), waiting, background with Stop, settled, ended without an outcome. */
export const cardStates = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Running, work shown">
        <ChildWorkCard child={childWork.exploreRunning} activity={exploreLive} defaultShowWork />
      </Labeled>
      <Labeled name="Waiting, in the background">
        <ChildWorkCard child={childWork.pingWaiting} activity={<ToolRun run={pingActivity.waiting} />} />
        <ChildWorkCard child={childWork.exploreBackground} activity={exploreLive} onStop={noop} />
      </Labeled>
      <Labeled name="Settled">
        <ChildWorkCard child={childWork.pingCompleted} activity={<ToolRun run={pingActivity.done} />} />
        <ChildWorkCard child={childWork.pingFailed} />
        <ChildWorkCard child={childWork.pingStopped} />
        <ChildWorkCard child={childWork.researcherEnded} activity={<ToolRun run={researcherActivity.done} />} />
        <ChildWorkCard child={childWork.pingUnknown} />
      </Labeled>
    </ChatFrame>
  )
})

/** B in Turns: a waiting child with the shared card in the composer's place, then three children side by side. */
export const cardTurns = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={parentPrompts.codex} />}
        bar={parentBars.waiting}
        work={<ChildWorkCard child={childWork.pingWaiting} activity={<ToolRun run={pingActivity.waiting} />} />}
      />
      <ApprovalCard
        request={{ ...childApproval, title: childRequestTitle(childWork.pingWaiting.title, childApproval.title) }}
        onCancel={noop}
      />
      <SessionTurn
        user={<UserMessage message={parentPrompts.several} />}
        bar={parentBars.severalWorking}
        work={<ChildWorkCards items={[...severalLive, childWork.researcherRunning].map((child) => ({ child }))} />}
      />
      <SessionTurn
        user={<UserMessage message={parentPrompts.claude} />}
        bar={parentBars.claudeSettled}
        work={<ToolRun run={parentDocsRun} />}
        kept={<ChildWorkCard child={childWork.exploreBackground} activity={exploreLive} onStop={noop} />}
        answer={<AssistantMessage message={parentAnswers.claude} showControls />}
      />
    </ChatFrame>
  )
})

/** C: every state as a link that opens the child's own conversation, and a group of three. */
export const linkStates = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Running, in the background, waiting">
        <ChildWorkLink child={childWork.pingRunning} onOpen={noop} />
        <ChildWorkLink child={childWork.exploreBackground} onOpen={noop} />
        <ChildWorkLink child={childWork.pingWaiting} onOpen={noop} />
      </Labeled>
      <Labeled name="Settled">
        <ChildWorkLink child={childWork.pingCompleted} onOpen={noop} />
        <ChildWorkLink child={childWork.pingFailed} onOpen={noop} />
        <ChildWorkLink child={childWork.pingStopped} onOpen={noop} />
        <ChildWorkLink child={childWork.researcherEnded} onOpen={noop} />
        <ChildWorkLink child={childWork.pingUnknown} onOpen={noop} />
      </Labeled>
      <Labeled name="Several, live and settled">
        <ChildWorkLinkGroup members={severalLive} onOpen={noop} />
        <ChildWorkLinkGroup members={severalSettled} onOpen={noop} defaultExpanded />
      </Labeled>
    </ChatFrame>
  )
})

/** C, opened: the child's own read-only conversation in place of the parent's, with the way back. */
export const linkOpened = defineFixture({
  render: () => (
    <ChatFrame>
      <ChildWorkConversation child={childWork.exploreRunning} parentTitle="PTY reader errors" onBack={noop}>
        <UserMessage message={{ text: childWork.exploreRunning.brief, timeLabel: '4:20 PM', delivery: 'sent' }} />
        <SessionTurn
          user={null}
          bar={{ status: 'working', durationLabel: childWork.exploreRunning.elapsedLabel }}
          work={exploreLive}
        />
      </ChildWorkConversation>
      <Labeled name="Antigravity: only the prefixed calls">
        <ChildWorkConversation child={childWork.researcherEnded} parentTitle="Queue test survey" onBack={noop}>
          <UserMessage message={{ text: childWork.researcherEnded.brief, timeLabel: '4:31 PM', delivery: 'sent' }} />
          <ToolRun run={researcherActivity.done} defaultExpanded />
        </ChildWorkConversation>
      </Labeled>
    </ChatFrame>
  )
})
