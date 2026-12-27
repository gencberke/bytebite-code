import type { BackgroundSessions } from '@/app-source/background-tasks-source'
import type { SessionSearchSource } from '@/app-source/session-search-source'
import { useContext, useMemo, useSyncExternalStore } from 'react'
import { EnvironmentListsContext, type EnvironmentList, type EnvironmentLists } from '@/app/environment-lists'
import { searchEnvironments, type SearchEnvironment } from '@/app/environment-search'
import { useSessionSearch, type CombinedSearchResults, type SearchRequest } from '@/app/use-session-search'
import type { SidebarView } from '@/app/session-controller'
import type { SessionController } from '@/app/session-controller'
import { activityTimeLabel } from '@/components/session-list/session-list-wording'
import type { SessionDevice } from '@/components/session-list/session-list-view'
import { EnvironmentContext, type EnvironmentMenu } from '@/components/remote/environment'
import type { Project, SessionSummary } from '@/generated/contracts'
import { asksForActions, type PaletteCommand } from '@/components/session-search/palette-commands'
import { SessionSearchPalette } from '@/components/session-search/session-search-palette'
import type { SessionSearchResultsView } from '@/components/session-search/session-search-view'
import { listedSessions, sessionRow } from './session-list-mapping'
import { useNarrowWeb } from '@/components/app-shell/mobile-navigation'
import { windowCommands, type FrameActions } from './window-commands'

const searches = (query: string) => !asksForActions(query)
const noLists: readonly EnvironmentList[] = []
const noView: ReturnType<EnvironmentLists['view']['read']> = {}
const subscribeNothing = () => () => undefined

type PaletteEnvironment = SearchEnvironment & {
  name: string
  online: boolean
  device: SessionDevice
}

type EnvironmentSnapshot = {
  id: string
  sidebar: SidebarView
  background?: BackgroundSessions
}

function paletteEnvironments({
  lists,
  only,
  currentId,
  controller,
  source,
  menu
}: {
  lists: readonly EnvironmentList[]
  only?: string
  currentId: string
  controller: SessionController
  source: SessionSearchSource
  menu?: EnvironmentMenu
}): PaletteEnvironment[] {
  const environments = searchEnvironments({ lists, only, currentId, controller, source })
  if (menu) {
    const place = new Map(menu.computers.map((computer, index) => [computer.id, index]))
    environments.sort(
      (a, b) => (place.get(a.id) ?? Number.MAX_SAFE_INTEGER) - (place.get(b.id) ?? Number.MAX_SAFE_INTEGER)
    )
  }
  return environments.map((environment) => {
    const computer = menu?.computers.find((item) => item.id === environment.id)
    const name = computer?.name ?? (menu && menu.id === environment.id ? menu.name : undefined) ?? environment.id
    const online = environment.id === 'local' ? true : (computer?.online ?? true)
    return {
      ...environment,
      online,
      name,
      device: { name, kind: computer?.kind, online }
    }
  })
}

function useEnvironmentSnapshots(environments: readonly PaletteEnvironment[]) {
  const store = useMemo(() => {
    let cached: EnvironmentSnapshot[] = []
    const read = () => {
      let changed = false
      const next = environments.map((environment, index) => {
        const sidebar = environment.controller.sidebar.read()
        const background = environment.controller.source.backgroundTasks?.backgroundTaskSessions()
        const previous = cached[index]
        if (
          previous &&
          previous.id === environment.id &&
          previous.sidebar === sidebar &&
          previous.background === background
        )
          return previous
        changed = true
        return { id: environment.id, sidebar, background }
      })
      if (changed || next.length !== cached.length) cached = next
      return cached
    }
    return {
      subscribe(listener: () => void) {
        const stops = environments.flatMap((environment) => [
          environment.controller.sidebar.subscribe(listener),
          environment.controller.source.backgroundTasks?.subscribe(listener)
        ])
        return () => stops.forEach((stop) => stop?.())
      },
      read
    }
  }, [environments])
  return useSyncExternalStore(store.subscribe, store.read)
}

function resultRows(
  result: CombinedSearchResults,
  environments: readonly PaletteEnvironment[],
  snapshots: readonly EnvironmentSnapshot[],
  partial: boolean
): SessionSearchResultsView {
  const readers = new Map(
    environments.flatMap((environment) => {
      const snapshot = snapshots.find((item) => item.id === environment.id)
      if (!snapshot) return []
      const summaries = new Map(listedSessions(snapshot.sidebar.sessions).map((session) => [session.id, session]))
      const projects = new Map(snapshot.sidebar.projects.map((project) => [project.id, project]))
      return [[environment.id, { environment, snapshot, summaries, projects }] as const]
    })
  )
  const showDevice = environments.length > 1 || environments[0]?.id !== 'local'
  const now = Date.now()
  const projectOf = (projects: Map<string, Project>, summary: SessionSummary) =>
    projects.get(summary.projectId ?? '') ?? {
      id: '',
      name: summary.workspace.split(/[/\\]/).filter(Boolean).at(-1) ?? ''
    }
  const sessions = result.environments.flatMap(({ environmentId, rows }) => {
    const reader = readers.get(environmentId)
    if (!reader) return []
    return rows.sessions.flatMap(({ sessionId, title, titleMatches, recentAtMs }) => {
      const summary = reader.summaries.get(sessionId)
      if (!summary) return []
      const listed = sessionRow(summary, reader.snapshot.background?.get(sessionId))
      return [
        {
          environmentId,
          sessionId,
          title,
          titleMatches,
          provider: listed.provider,
          project: projectOf(reader.projects, summary),
          state: listed.state,
          timeLabel: activityTimeLabel(recentAtMs, now),
          device: showDevice ? reader.environment.device : undefined
        }
      ]
    })
  })
  const unavailable = result.failedEnvironmentIds.map(
    (id) => environments.find((environment) => environment.id === id)?.device.name ?? id
  )
  const unavailableField = unavailable.length ? { unavailable } : {}
  if (!result.query.trim()) return { kind: 'recent', sessions, ...unavailableField }
  const messages = result.environments.flatMap(({ environmentId, rows }) => {
    const reader = readers.get(environmentId)
    if (!reader) return []
    return rows.messages.flatMap(({ sessionId, messageId, author, snippet, snippetMatches, createdAtMs }) => {
      const summary = reader.summaries.get(sessionId)
      if (!summary) return []
      return [
        {
          environmentId,
          sessionId,
          messageId,
          author,
          snippet,
          snippetMatches,
          sessionTitle: summary.title,
          project: projectOf(reader.projects, summary),
          timeLabel: activityTimeLabel(createdAtMs, now),
          device: showDevice ? reader.environment.device : undefined
        }
      ]
    })
  })
  if (partial && !sessions.length) return { kind: 'searching' }
  return { kind: 'results', sessions, messages, partial, ...unavailableField }
}

export function SessionSearch({ actions, ...props }: Omit<SearchRequest, 'searches'> & { actions: FrameActions }) {
  const { controller, source } = props
  const listsContext = useContext(EnvironmentListsContext)
  const menu = useContext(EnvironmentContext)
  const lists = useSyncExternalStore(listsContext?.subscribe ?? subscribeNothing, () => listsContext?.read() ?? noLists)
  const view = useSyncExternalStore(
    listsContext?.view.subscribe ?? subscribeNothing,
    () => listsContext?.view.read() ?? noView
  )
  const only = useNarrowWeb() ? view.only : undefined
  const currentId = props.environmentId ?? menu?.id ?? 'local'
  const menuKey = menu
    ? [
        menu.id,
        menu.name,
        ...menu.computers.flatMap((computer) => [
          computer.id,
          computer.name,
          computer.kind ?? '',
          computer.online ? '1' : '0'
        ])
      ].join('\u001f')
    : ''
  const environments = useMemo(
    () => paletteEnvironments({ lists, only, currentId, controller, source, menu }),
    // menuKey follows every menu field used here.
    [lists, only, currentId, controller, source, menuKey]
  )
  const snapshots = useEnvironmentSnapshots(environments)
  const sidebar = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const selection = useSyncExternalStore(controller.selectedSession.subscribe, controller.selectedSession.read)
  const commands = useMemo(
    () => windowCommands(controller, actions, sidebar, selection),
    [controller, actions, sidebar, selection]
  )
  const { query, result, partial, missing, opening, failed, reset, open, dismiss, transfer } = useSessionSearch({
    ...props,
    environmentId: currentId,
    environments,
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
      onOpen={(id, messageId, environmentId) => void open(id, messageId, environmentId)}
      results={
        failed
          ? { kind: 'error', retry: () => reset(query) }
          : !result || opening
            ? { kind: 'searching' }
            : resultRows(result, environments, snapshots, partial)
      }
    />
  )
}
