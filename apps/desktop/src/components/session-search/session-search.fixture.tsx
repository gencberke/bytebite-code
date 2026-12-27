import { SessionFind, type FindView } from './session-find'
import { SessionSearchPanel } from './session-search-panel'
import { defineFixture } from '@/fixtures/define-fixture'
import { SessionSearchPaletteDemo, SessionSearchPanelDemo } from './session-search-demo'

export const recent = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo /> })

export const sessionsAndMessages = defineFixture({
  width: 576,
  render: () => <SessionSearchPanelDemo initialQuery="reader" />
})

export const sessionsOnly = defineFixture({
  width: 576,
  render: () => <SessionSearchPanelDemo initialQuery="idempotency" />
})

export const noMatches = defineFixture({
  width: 576,
  render: () => <SessionSearchPanelDemo initialQuery="kubernetes" />
})

// Pending (GEN-348): the app's actions, asked for with ">" and beside matching Sessions.
export const actionsOnly = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo initialQuery=">" /> })

export const actionByName = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo initialQuery="theme" /> })

export const palette = defineFixture({ width: 576, render: () => <SessionSearchPaletteDemo /> })

const previewFind = (view: FindView, query = 'peer finished') =>
  defineFixture({
    width: 576,
    render: () => (
      <SessionFind
        query={query}
        view={view}
        onQueryChange={() => undefined}
        onMove={() => undefined}
        onClose={() => undefined}
      />
    )
  })

export const find = previewFind({ kind: 'ready', current: 1, total: 1 })
export const findBlank = previewFind({ kind: 'idle' }, '')
export const findMultiple = previewFind({ kind: 'ready', current: 2, total: 7 })
export const findEmpty = previewFind({ kind: 'ready', current: 0, total: 0 })
export const findLoading = previewFind({ kind: 'searching' })
export const findError = previewFind({ kind: 'error' })
export const findMissing = previewFind({ kind: 'missing' })
export const searchError = defineFixture({
  width: 576,
  render: () => (
    <SessionSearchPanel
      query="reader"
      onQueryChange={() => undefined}
      results={{ kind: 'error', retry: () => undefined }}
      onOpen={() => undefined}
    />
  )
})

// A single message result in the same palette used by the multi-group gallery example.
export const savedReply = defineFixture({
  width: 576,
  render: () => (
    <div className="surface-floating overflow-hidden">
      <SessionSearchPanel
        query="peer finished"
        onQueryChange={() => undefined}
        onOpen={() => undefined}
        results={{
          kind: 'results',
          sessions: [],
          messages: [
            {
              environmentId: 'local',
              messageId: 'reply',
              sessionId: 'history',
              sessionTitle: 'Read fixture.txt and finish the H1 fixture.',
              project: { id: 'test', name: 'Workspace' },
              author: 'assistant',
              timeLabel: 'now',
              snippet: 'Codex peer finished.',
              snippetMatches: [
                { start: 6, end: 10 },
                { start: 11, end: 19 }
              ]
            }
          ]
        }}
      />
    </div>
  )
})
