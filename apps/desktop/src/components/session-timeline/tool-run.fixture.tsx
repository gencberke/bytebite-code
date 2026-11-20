import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ReasoningRow } from './reasoning-row'
import { cleanRun, liveRun, reasoning, settledRun } from './timeline-samples'
import { ToolLine } from './tool-line'
import { ToolRun } from './tool-run'
import { toolCallVerb, toolRunSummary } from './tool-call-wording'
import type { ToolCallView } from './timeline-view'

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

const externalTools: ToolCallView[] = [
  {
    id: 'mcp-ok',
    kind: 'mcp',
    verb: 'Used',
    target: 'docs.lookup',
    input: '{"section":"History"}',
    output: 'History reference found',
    status: 'succeeded'
  },
  {
    id: 'mcp-error',
    kind: 'mcp',
    verb: 'Tried to use',
    target: 'docs.read_page',
    input: '{"path":"/missing"}',
    output: 'Page not found',
    status: 'failed'
  },
  {
    id: 'web',
    kind: 'web',
    verb: 'Searched',
    target: 'local documentation',
    input: 'local documentation\nrelease notes',
    output: '[{"title":"Manual","url":"https://example.invalid/manual"}]',
    status: 'succeeded'
  }
]

function ExternalToolRun({ live = false }: { live?: boolean }) {
  const calls = live
    ? externalTools.map((call): ToolCallView => ({
        ...call,
        verb: toolCallVerb(call.kind, 'running'),
        status: 'running',
        output: undefined
      }))
    : externalTools
  return (
    <ChatFrame>
      <ToolRun
        run={{ summary: toolRunSummary(calls, live), calls, live }}
        defaultExpanded
        renderCalls={(expanded) =>
          expanded ? calls.map((call) => <ToolLine key={call.id} call={call} defaultExpanded />) : null
        }
      />
    </ChatFrame>
  )
}

export const externalToolsRunning = defineFixture({ render: () => <ExternalToolRun live /> })
export const externalToolsSettled = defineFixture({ render: () => <ExternalToolRun /> })
