import { ChatFrame } from '@/fixtures/chat-frame'
import { defineFixture } from '@/fixtures/define-fixture'
import { ToolDetailContent, ToolLine } from './tool-line'
import { HistoryContent } from './history-content'

export const commandOutputSuccess = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolLine
        defaultExpanded
        call={{
          id: 'command-success',
          kind: 'command',
          verb: 'Ran',
          target: 'Build project',
          status: 'succeeded',
          command: 'pnpm build',
          output: Array.from({ length: 20 }, (_, index) => `Build step ${index + 1} completed`).join('\n'),
          exitCode: 0
        }}
      />
    </ChatFrame>
  )
})

export const commandOutputFailed = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolLine
        defaultExpanded
        call={{
          id: 'command-failed',
          kind: 'command',
          verb: 'Ran',
          target: 'Build project',
          status: 'failed',
          command: 'pnpm build',
          output: 'Build failed.\n  Check the configuration and try again.',
          exitCode: 1
        }}
      />
    </ChatFrame>
  )
})

export const commandOutputDropNotice = defineFixture({
  render: () => (
    <ChatFrame>
      <ToolLine
        defaultExpanded
        call={{
          id: 'command-output-drop',
          kind: 'command',
          verb: 'Ran',
          target: 'Inspect output',
          status: 'succeeded',
          command: 'cat output.log',
          output: '[Output truncated: 2048 bytes dropped]\nRetained output follows.\n',
          exitCode: 0
        }}
      />
    </ChatFrame>
  )
})

// Pending real-data additions; the three existing references above are preserved.
function RefreshingOutput({ pending, ready = false }: { pending: boolean; ready?: boolean }) {
  return (
    <ChatFrame>
      <ToolLine
        defaultExpanded
        call={{ id: 'retained-output', kind: 'command', verb: 'Running', target: 'Inspect output', status: 'running' }}
        hasContent
        renderDetails={() => (
          <HistoryContent
            view={{ pending, error: pending || ready ? undefined : 'The visible history exceeds its retained window' }}
            onRetry={() => {}}
          >
            <ToolDetailContent
              command="cat output.log"
              output={Array.from({ length: 20 }, (_, index) => `Previously loaded output line ${index + 1}`).join('\n')}
              outputDroppedBytes={2048}
              copyDisabled={!ready}
              failed={false}
            />
          </HistoryContent>
        )}
      />
    </ChatFrame>
  )
}
export const commandOutputRefreshing = defineFixture({ render: () => <RefreshingOutput pending /> })
export const commandOutputRetainedRetry = defineFixture({ render: () => <RefreshingOutput pending={false} /> })
export const commandOutputRetainedReady = defineFixture({ render: () => <RefreshingOutput pending={false} ready /> })
