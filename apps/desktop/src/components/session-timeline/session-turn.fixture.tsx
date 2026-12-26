import { Fragment, useState, type ReactNode } from 'react'
import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { AssistantMessage } from './assistant-message'
import { DayLine } from './day-line'
import { ReasoningRow } from './reasoning-row'
import { SessionTurn } from './session-turn'
import { TimelineDetailContext, type TimelineDetail } from './timeline-detail'
import type { TurnBarView } from './timeline-view'
import { answer, bars, interimReply, liveRun, prompt, reasoning, settledRun } from './timeline-samples'
import { TurnOutcomeNotice } from './state-notices'
import { ToolRun } from './tool-run'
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

/** A conversation continued on another day. */
export const acrossDays = defineFixture({
  render: () => (
    <ChatFrame>
      {['Wednesday, December 23', 'Yesterday', 'Today'].map((label) => (
        <Fragment key={label}>
          <DayLine label={label} />
          <SessionTurn
            user={<UserMessage message={prompt} />}
            bar={bars.completed}
            work={work}
            answer={<AssistantMessage message={answer} showControls />}
          />
        </Fragment>
      ))}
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

// Pending (GEN-74): the first Turn of a Session in a new worktree, before the agent starts. The
// line says what the wait is; Stop stays where it always is.
export const creatingWorktree = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={{ ...prompt, text: 'Add idempotency keys to the payout endpoint.' }} />}
        bar={{ status: 'working', durationLabel: '3s', phase: 'creatingWorktree' }}
        work={null}
      />
    </ChatFrame>
  )
})

// Pending (GEN-74): Git could not create the worktree. The Turn fails with Git's reason; the next
// message creates the worktree again.
export const worktreeNotCreated = defineFixture({
  render: () => (
    <ChatFrame>
      <SessionTurn
        user={<UserMessage message={{ ...prompt, text: 'Add idempotency keys to the payout endpoint.' }} />}
        bar={{ status: 'failed', durationLabel: '1s', model: 'Opus 5.5' }}
        work={null}
        kept={
          <TurnOutcomeNotice
            status="failed"
            error="The worktree could not be created."
            failureDetail="fatal: could not create leading directories of '/Users/example/Library/Application Support/dev.bytebite.code/worktrees/ledger-api/bytebite-1a2b3c4d-9f2e41c07b6d5a83/.git': Permission denied"
            unsavedContent={false}
          />
        }
      />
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

/** Pointing at the token count tells cached input from new input and output. */
export const lineTokens = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="h-28">
        <TurnLine
          bar={{
            status: 'completed',
            durationLabel: '1m 31s',
            model: 'GPT-6.1',
            tokensLabel: '905k tokens',
            tokensBreakdown: [
              { label: 'Read from cache', value: '861,184' },
              { label: 'New input', value: '38,816' },
              { label: 'Output', value: '5,440' }
            ]
          }}
          onToggle={() => {}}
          tokensOpen
        />
      </div>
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
