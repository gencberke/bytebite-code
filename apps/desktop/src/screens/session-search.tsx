import type { BackgroundSessions } from '@/app-source/background-tasks-source'
import { useMemo, useSyncExternalStore } from 'react'
import { useSessionSearch, type SearchRequest } from '@/app/use-session-search'
import type { SidebarView } from '@/app/session-controller'
import { activityTimeLabel } from '@/components/session-list/session-list-wording'
import { asksForActions, type PaletteCommand } from '@/components/session-search/palette-commands'
import { SessionSearchPalette } from '@/components/session-search/session-search-palette'
import type { SessionSearchResultsView } from '@/components/session-search/session-search-view'
import type { SessionSearchResults } from '@/generated/contracts'
import { listedSessions, sessionRow } from './session-list-mapping'
import { windowCommands, type FrameActions } from './window-commands'

const searches = (query: string) => !asksForActions(query)

function resultRows(
  result: SessionSearchResults,
  sidebar: SidebarView,
  partial: boolean,
  background?: BackgroundSessions
): SessionSearchResultsView {
  const summaries = new Map(listedSessions(sidebar.sessions).map((s) => [s.id, s]))
  const projects = new Map(sidebar.projects.map((p) => [p.id, p]))
  const now = Date.now()
  const context = (sessionId: string) => {
    const summary = summaries.get(sessionId)
    if (!summary) return
    const project = projects.get(summary.projectId ?? '') ?? {
      id: '',
      name: summary.workspace.split(/[/\\]/).filter(Boolean).at(-1) ?? ''
    }
    return { summary, project }
  }
  const sessions = result.sessions.flatMap(({ sessionId, title, titleMatches, recentAtMs }) => {
    const row = context(sessionId)
    const listed = row && sessionRow(row.summary, background?.get(sessionId))
    return listed
      ? [
          {
            sessionId,
            title,
            titleMatches,
            provider: listed.provider,
            project: row.project,
            state: listed.state,
            timeLabel: activityTimeLabel(recentAtMs, now)
          }
        ]
      : []
  })
  if (!result.query.trim()) return { kind: 'recent', sessions }
  const messages = result.messages.flatMap(({ sessionId, messageId, author, snippet, snippetMatches, createdAtMs }) => {
    const row = context(sessionId)
    return row
      ? [
          {
            sessionId,
            messageId,
            author,
            snippet,
            snippetMatches,
            sessionTitle: row.summary.title,
            project: row.project,
            timeLabel: activityTimeLabel(createdAtMs, now)
          }
        ]
      : []
  })
  if (partial && !sessions.length) return { kind: 'searching' }
  return { kind: 'results', sessions, messages, partial }
}

export function SessionSearch({ actions, ...props }: Omit<SearchRequest, 'searches'> & { actions: FrameActions }) {
  const { controller } = props
  const sidebar = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const selection = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const commands = useMemo(
    () => windowCommands(controller, actions, sidebar, selection),
    [controller, actions, sidebar, selection]
  )
  const { query, result, partial, missing, opening, failed, reset, open, dismiss, transfer } = useSessionSearch({
    ...props,
    searches
  })
  const run = (command: PaletteCommand) => {
    // An action that moves focus keeps it; after the others the reader is back where they were.
    transfer.current = !!command.movesFocus
    dismiss()
    command.run()
  }
  return (
    <SessionSearchPalette
      open
      transferFocus={() => transfer.current}
      onOpenChange={(shown) => {
        if (!shown) dismiss()
      }}
      query={query}
      onQueryChange={(value) => reset(Array.from(value).slice(0, 200).join(''))}
      missing={missing}
      commands={commands}
      onCommand={run}
      onOpen={(id, messageId) => void open(id, messageId)}
      results={
        failed
          ? { kind: 'error', retry: () => reset(query) }
          : !result || opening
            ? { kind: 'searching' }
            : resultRows(result, sidebar, partial, controller.source.backgroundTasks?.backgroundTaskSessions())
      }
    />
  )
}
