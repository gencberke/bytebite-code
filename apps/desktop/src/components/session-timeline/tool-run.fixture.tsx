import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { OpenFileContext } from './file-reference'
import { ReasoningRow } from './reasoning-row'
import { cleanRun, editedRun, liveRun, reasoning, settledRun } from './timeline-samples'
import { ToolLine } from './tool-line'
import { TurnLine } from './turn-line'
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

const openInPanel = { destination: 'side-panel' as const, open: () => {} }
const exploredRun = {
  summary: 'Read 2 files, searched once',
  live: false,
  calls: editedRun.calls.filter((call) => call.kind === 'read' || call.kind === 'search')
}

export const exploredAndEdited = defineFixture({
  render: () => (
    <ChatFrame>
      <OpenFileContext.Provider value={openInPanel}>
        <div className="flex flex-col gap-1">
          <ToolRun run={exploredRun} />
          <ToolRun run={editedRun} defaultExpanded />
        </div>
      </OpenFileContext.Provider>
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
          summary: 'Did not edit 1 file',
          live: false,
          calls: [
            {
              id: 'declined-write',
              kind: 'edit',
              target: 'approved.txt',
              status: 'declined',
              verb: 'Did not edit',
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

const hostedCalls: ToolCallView[] = [
  { id: 'advice', kind: 'other', verb: 'Used', target: 'advisor', status: 'succeeded', output: 'Looks right.' },
  {
    id: 'search',
    kind: 'web',
    verb: 'Searched',
    target: 'Capital of France',
    status: 'succeeded',
    input: '{"query":"Capital of France"}',
    output: 'Paris\nhttps://example.com/paris'
  },
  { id: 'retry', kind: 'other', verb: 'Tried to use', target: 'advisor', status: 'failed', output: 'overloaded' },
  {
    id: 'read',
    kind: 'read',
    verb: 'Read',
    target: 'records',
    path: 'records',
    status: 'succeeded',
    input: '{"file_path":"records"}',
    output: '12'
  }
]

function HostedToolRun({ calls, open }: { calls: ToolCallView[]; open: string }) {
  return (
    <ChatFrame>
      <OpenFileContext.Provider value={openInPanel}>
        <ToolRun
          run={{ summary: toolRunSummary(calls, false), calls: calls, live: false }}
          defaultExpanded
          renderCalls={(expanded) =>
            expanded
              ? calls.map((call) => <ToolLine key={call.id} call={call} defaultExpanded={call.id === open} />)
              : null
          }
        />
      </OpenFileContext.Provider>
    </ChatFrame>
  )
}

const hostedVariants: ToolCallView[] = [
  ...hostedCalls,
  { id: 'tools', kind: 'other', verb: 'Used', target: 'tool_search_tool_bm25', status: 'succeeded', output: 'Lookup' },
  {
    id: 'shell',
    kind: 'command',
    verb: 'Tried to run',
    target: 'echo "Running check"',
    command: '  echo "Running check"\nexit 7\n',
    status: 'failed',
    output: 'Exit code: 7\nRunning check\nCheck failed'
  },
  {
    id: 'editor',
    kind: 'other',
    verb: 'Used',
    target: 'text_editor_code_execution',
    status: 'succeeded',
    output: 'Notes'
  }
]

export const hostedToolDetails = defineFixture({ render: () => <HostedToolRun calls={hostedCalls} open="search" /> })
export const hostedShell = defineFixture({ render: () => <HostedToolRun calls={hostedVariants} open="shell" /> })

const classifiedCalls: ToolCallView[] = [
  {
    id: 'status',
    kind: 'command',
    verb: 'Ran',
    target: 'cat docs/status.md',
    intent: 'Read project status and list top-level layout',
    status: 'succeeded',
    exitCode: 0,
    command: 'cat docs/status.md && ls',
    output: '# Status'
  },
  { id: 'decisions', kind: 'read', verb: 'Read', target: 'docs/decisions.md', status: 'succeeded' },
  { id: 'grep', kind: 'search', verb: 'Searched', target: 'ToolKind in crates', status: 'succeeded' }
]

/** Calls the adapters classified: a described shell command, a read and a code search. */
export const classifiedRun = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolRun
        run={{ calls: classifiedCalls, summary: toolRunSummary(classifiedCalls, false), live: false }}
        defaultExpanded
      />
    </ChatFrame>
  )
})

// GEN-316. The current thought stays outside the earlier, interleaved work.
function CompactActivity({ expanded, running = false }: { expanded: boolean; running?: boolean }) {
  const calls: ToolCallView[] = [
    {
      id: 'check',
      kind: 'command',
      status: 'succeeded',
      verb: 'Ran',
      target: 'scripts/check.mjs',
      command: 'node scripts/check.mjs --quick'
    },
    { id: 'verify', kind: 'command', status: 'succeeded', verb: 'Ran', target: 'git status', command: 'git status' }
  ]
  if (running) calls[1] = { ...calls[1]!, status: 'running', verb: 'Running' }
  const thought = (text: string) => <ReasoningRow reasoning={{ label: 'Thinking', text }} />
  return (
    <ChatFrame>
      <div className="flex flex-col gap-3">
        <TurnLine bar={{ status: 'working', durationLabel: '3m 12s' }} />
        <div className="flex flex-col gap-1">
          <ToolRun
            run={{ calls, live: running, summary: toolRunSummary(calls, running) }}
            currentCall={running ? <ToolLine call={calls[1]!} /> : undefined}
            defaultExpanded={expanded}
            renderCalls={(open, separateId) =>
              open && (
                <>
                  {thought('Compare the results.')}
                  {thought('Check the output.')}
                  <ToolLine call={calls[0]!} />
                  {thought('Review the command.')}
                  {!separateId && <ToolLine call={calls[1]!} />}
                </>
              )
            }
          />
          {!running && thought('Check the files.')}
        </div>
      </div>
    </ChatFrame>
  )
}
export const compactActivity = defineFixture({ render: () => <CompactActivity expanded={false} /> })
export const expandedActivity = defineFixture({ render: () => <CompactActivity expanded /> })
export const runningActivity = defineFixture({ render: () => <CompactActivity expanded={false} running /> })
