import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { ReasoningRow } from './reasoning-row'
import { SessionTurn } from './session-turn'
import { TimelineDetailContext, type TimelineDetail } from './timeline-detail'
import { answer, bars, interimReply, liveRun, prompt, reasoning, settledRun } from './timeline-samples'
import { ToolRun } from './tool-run'
import { TurnActivityLine } from './turn-activity-line'
import { TurnBar } from './turn-bar'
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
            <TurnActivityLine label="Working…" />
          </>
        }
      />
    </ChatFrame>
  )
})

export const barStates = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-2">
        <TurnBar bar={bars.working} />
        <TurnBar bar={{ ...bars.working, status: 'stopping' }} />
        <TurnBar bar={bars.completed} expanded={false} onToggle={() => {}} />
        <TurnBar bar={bars.interrupted} expanded onToggle={() => {}} />
        <TurnBar bar={bars.failed} />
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
