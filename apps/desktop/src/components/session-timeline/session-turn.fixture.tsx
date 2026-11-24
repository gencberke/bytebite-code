import { useState, type ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { ReasoningRow } from './reasoning-row'
import { SessionTurn } from './session-turn'
import { TimelineDetailContext, type TimelineDetail } from './timeline-detail'
import type { TurnBarView } from './timeline-view'
import { answer, bars, interimReply, liveRun, prompt, reasoning, settledRun } from './timeline-samples'
import { ToolRun } from './tool-run'
import { TurnWorkingLine } from './turn-activity-line'
import { TurnLine } from './turn-line'
import { UserMessage } from './user-message'

const work = (
  <>
    <ReasoningRow reasoning={reasoning} />
    <AssistantMessage message={interimReply} />
    <ToolRun run={settledRun} />
  </>
)

export const settledFolded = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={prompt} />}
        bar={bars.completed}
        work={work}
        answer={<AssistantMessage message={answer} showControls />}
      />
    </ChatFrame>
  )
})

export const settledUnfolded = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={prompt} />}
        bar={bars.completed}
        work={work}
        answer={<AssistantMessage message={answer} showControls />}
        defaultExpanded
      />
    </ChatFrame>
  )
})

export const working = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={{ ...prompt, text: 'Run `sleep 20 && echo done`, then summarize.' }} />}
        bar={bars.working}
        work={
          <>
            <AssistantMessage message={{ ...interimReply, text: "I'll start the command now." }} />
            <ToolRun run={liveRun} />
            <TurnWorkingLine />
          </>
        }
      />
    </ChatFrame>
  )
})

export const failed = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn user={<UserMessage message={prompt} />} bar={bars.failed} work={work} />
    </ChatFrame>
  )
})

function Labeled({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-muted-foreground">{name}</h3>
      {children}
    </div>
  )
}

function FoldableLine({ bar, expanded: initial = false }: { bar: TurnBarView; expanded?: boolean }) {
  const [expanded, setExpanded] = useState(initial)
  return <TurnLine bar={bar} expanded={expanded} onToggle={() => setExpanded(!expanded)} />
}

/** Every state of the line: live lines breathe and do not fold; settled ones are disclosures. */
export const lineStates = defineFixture({
  render: () => (
    <ChatFrame>
      <Labeled name="Working">
        <TurnLine bar={bars.working} />
      </Labeled>
      <Labeled name="Stopping">
        <TurnLine bar={{ ...bars.working, status: 'stopping', durationLabel: '14s' }} />
      </Labeled>
      <Labeled name="Settled, folded">
        <FoldableLine bar={bars.completed} />
      </Labeled>
      <Labeled name="Settled, expanded">
        <FoldableLine bar={bars.completed} expanded />
      </Labeled>
      <Labeled name="Settled, no model or usage yet">
        <FoldableLine bar={{ status: 'completed', durationLabel: '8s' }} />
      </Labeled>
      <Labeled name="Settled, long">
        <FoldableLine bar={bars.long} />
      </Labeled>
      <Labeled name="Interrupted">
        <FoldableLine bar={bars.interrupted} />
      </Labeled>
      <Labeled name="Failed">
        <FoldableLine bar={bars.failed} />
      </Labeled>
    </ChatFrame>
  )
})

/** The longest line at a narrow column: it ends in an ellipsis, and the chevron stays. */
export const lineNarrow = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="w-64">
        <FoldableLine bar={bars.long} />
      </div>
    </ChatFrame>
  )
})

// X20: the same settled turn, opened, under the detail settings.
function DetailTurn({ detail }: { detail: TimelineDetail }) {
  return (
    <TimelineDetailContext.Provider value={detail}>
      <ChatFrame>
        <SessionTurn
          user={<UserMessage message={prompt} />}
          bar={bars.completed}
          work={work}
          answer={<AssistantMessage message={answer} showControls />}
          defaultExpanded
        />
      </ChatFrame>
    </TimelineDetailContext.Provider>
  )
}

export const detailEverythingOpen = defineFixture({
  render: () => <DetailTurn detail={{ reasoning: 'open', toolCalls: 'open', commandOutput: 'open' }} />
})

export const detailReasoningHidden = defineFixture({
  render: () => <DetailTurn detail={{ reasoning: 'hidden', toolCalls: 'folded', commandOutput: 'folded' }} />
})
