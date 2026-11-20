import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ReasoningRow } from './reasoning-row'
import { cleanRun, liveRun, reasoning, settledRun } from './timeline-samples'
import { ToolLine } from './tool-line'
import { ToolRun } from './tool-run'

export const foldedRuns = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col gap-1">
        <ReasoningRow reasoning={reasoning} />
        <ToolRun run={settledRun} />
        <ToolRun run={cleanRun} />
        <ToolRun run={liveRun} />
      </div>
    </ChatFrame>
  )
})

export const openRunWithFailure = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolRun run={settledRun} defaultExpanded />
    </ChatFrame>
  )
})

export const declined = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolRun
        run={{
          summary: 'Used 1 tool',
          live: false,
          calls: [
            {
              id: 'declined-write',
              kind: 'other',
              target: 'Write',
              status: 'declined',
              verb: 'Did not use',
              output: 'Denied'
            }
          ]
        }}
        defaultExpanded
      />
    </ChatFrame>
  )
})

export const unconfirmedOutcome = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolRun
        run={{
          summary: 'Outcome unconfirmed · Provider work',
          live: false,
          calls: [
            {
              id: 'unconfirmed-work',
              kind: 'command',
              target: 'Provider work',
              output: 'Output retained before the provider exited.',
              status: 'unknown',
              verb: 'Outcome unconfirmed',
              exitCode: undefined
            }
          ]
        }}
        defaultExpanded
      />
    </ChatFrame>
  )
})

export const openLinesWithOutput = defineFixture({
  render: () => (
    <ChatFrame>
      <div className="flex flex-col">
        {settledRun.calls.map((call) => (
          <ToolLine key={call.id} call={call} defaultExpanded />
        ))}
      </div>
    </ChatFrame>
  )
})

export const openReasoning = defineFixture({
  render: () => (
    <ChatFrame>
      <ReasoningRow reasoning={reasoning} defaultExpanded />
    </ChatFrame>
  )
})
