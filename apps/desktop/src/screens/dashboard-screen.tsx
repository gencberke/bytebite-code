import { useCallback, useMemo, useSyncExternalStore } from 'react'
import { useDashboardRefresh } from '@/app/use-dashboard-refresh'
import { dashboardExcerpt, dashboardFor, revision, type SummaryInput } from '@/app/dashboard'
import type { SessionController } from '@/app/session-controller'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import type { DashboardSource } from '@/app-source/dashboard-source'
import type { ProviderState } from '@/app-source/provider-source'
import { Dashboard } from '@/components/dashboard/dashboard'
import type { DashboardRow, DashboardView } from '@/components/dashboard/dashboard-view'
import { sessionStateLabel, type SessionDevice } from '@/components/session-list/session-list-view'
import { activityTimeLabel } from '@/components/session-list/session-list-wording'
import { usePresentationTimeUntilChange } from '@/lib/presentation-clock'
import { listedSessions, sessionRow } from './session-list-mapping'
import { usageView } from './usage-limits-mapping'
import { usageHistoryView } from './usage-history-mapping'
import { subscribeToNothing } from './session-background-tasks'
import { useDashboardModels } from './dashboard-preferences'
import { messageTime } from './timeline-mapping'
import { useMergedLists } from './merged-lists'

type Connection = { controller: SessionController; source: DashboardSource }

function dashboardGroup(state: DashboardRow['state'], unread: boolean): DashboardRow['group'] {
  if (state === 'working' || state === 'background') return 'Working'
  if (state === 'done') return unread ? 'To review' : 'Done'
  return 'Needs you'
}

export function DashboardScreen({
  controller,
  source,
  providers,
  covered,
  onSelect,
  onSelectTarget
}: Connection & {
  providers?: ProviderState
  covered: boolean
  onSelect: (id: string) => void
  onSelectTarget?: (controller: SessionController, id: string) => void
}) {
  const flow = dashboardFor(controller, source)
  const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
  const actionError = useSyncExternalStore(controller.subscribe, () => controller.actionError)
  const limits = providers?.usageLimits
  const instances = providers?.instances
  const usage = useCallback((time: number) => usageView(limits ?? [], instances ?? [], time), [limits, instances])
  const now = usePresentationTimeUntilChange((time) => time - (time % 60_000) + 60_000)
  const minute = now - (now % 60_000)
  const sidebar = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const tasks = controller.source.backgroundTasks
  const background = useSyncExternalStore(tasks?.subscribe ?? subscribeToNothing, () => tasks?.backgroundTaskSessions())
  const merged = useMergedLists(controller, false)
  const localEnvironment = merged.find((environment) => !environment.other)
  const localEnvironmentId = localEnvironment?.id || 'local'
  const otherEnvironments = useMemo(
    () => merged.filter((environment) => environment.other && environment.controller !== controller),
    [merged, controller]
  )
  const localDevice: SessionDevice | undefined =
    localEnvironment?.device ?? (otherEnvironments.length ? { name: localEnvironmentId, online: true } : undefined)

  const local = useMemo(() => {
    const names = new Map(sidebar.projects.map((p) => [p.id, p.name]))
    const groups = new Map<string, SummaryInput>()
    const byProject = new Map<string, DashboardRow[]>()
    const entries = listedSessions(sidebar.sessions)
      .filter((s) => !s.archive)
      .sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs)
      .map((s) => {
        const row = sessionRow(s, background?.get(s.id))
        const project = s.projectId ? names.get(s.projectId) : undefined
        const group = dashboardGroup(row.state, s.unread)
        if (s.projectId && project) {
          const entry = groups.get(s.projectId) ?? { projectId: s.projectId, name: project, sessions: [] }
          if (entry.sessions.length < 5)
            entry.sessions.push({
              id: s.id,
              time: s.lastActivityAtMs,
              title: dashboardExcerpt(s.title, 160),
              status: sessionStateLabel[row.state],
              preview: dashboardExcerpt(row.preview ?? '', 420)
            })
          groups.set(s.projectId, entry)
        }
        const item: DashboardRow = {
          id: s.id,
          environmentId: localEnvironmentId,
          device: localDevice,
          title: s.title,
          time: activityTimeLabel(row.lastActivityAtMs, minute),
          preview: row.preview,
          project,
          state: row.state,
          group
        }
        if (s.projectId) {
          const list = byProject.get(s.projectId)
          if (list) list.push(item)
          else byProject.set(s.projectId, [item])
        }
        return { lastActivityAtMs: row.lastActivityAtMs, row: item }
      })
    return { entries, projects: [...groups.values()], byProject }
  }, [
    sidebar.sessions,
    sidebar.projects,
    background,
    minute,
    localEnvironmentId,
    localDevice?.name,
    localDevice?.kind,
    localDevice?.online
  ])

  const remoteEntries = useMemo(
    () =>
      otherEnvironments.flatMap((environment) => {
        const names = new Map(environment.projects.map((p) => [p.id, p.name]))
        const device: SessionDevice = environment.device ?? { name: environment.id, online: true }
        return environment.sessions
          .filter((s) => !s.archive)
          .sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs)
          .map((s) => {
            const row = sessionRow(s, environment.background?.get(s.id))
            const project = s.projectId ? names.get(s.projectId) : undefined
            const item: DashboardRow = {
              id: s.id,
              environmentId: environment.id,
              device,
              title: s.title,
              time: activityTimeLabel(row.lastActivityAtMs, minute),
              preview: row.preview,
              project,
              state: row.state,
              group: dashboardGroup(row.state, s.unread)
            }
            return { lastActivityAtMs: row.lastActivityAtMs, row: item }
          })
      }),
    [otherEnvironments, minute]
  )
  const rows = useMemo(
    () =>
      [...local.entries, ...remoteEntries]
        .sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs)
        .map((entry) => entry.row),
    [local.entries, remoteEntries]
  )
  const { projects, byProject } = local
  const recentCount = projects.findIndex((p) => p.sessions[0]!.time < now - 7 * 86400000)
  const recent = useMemo(() => (recentCount < 0 ? projects : projects.slice(0, recentCount)), [projects, recentCount])
  const { catalogs, selection } = useDashboardModels(providers, state)
  const resume =
    providers?.instances.find((instance) => instance.id === selection?.providerInstance)?.provider === 'Antigravity'
  const { open: openLocal, refresh } = useDashboardRefresh(
    controller,
    flow,
    state,
    selection,
    recent,
    covered,
    onSelect
  )
  const routes = useMemo(
    () => ({
      localEnvironmentId,
      openLocal,
      onSelectTarget,
      controllers: new Map(otherEnvironments.map((environment) => [environment.id, environment.controller]))
    }),
    [localEnvironmentId, openLocal, onSelectTarget, otherEnvironments]
  )
  const open = useCallback(
    (id: string, environmentId?: string) => {
      if (!environmentId || environmentId === routes.localEnvironmentId) {
        routes.openLocal(id)
        return
      }
      const target = routes.controllers.get(environmentId)
      if (target && routes.onSelectTarget) routes.onSelectTarget(target, id)
    },
    [routes]
  )
  const cards = useMemo(
    () =>
      recent.map((p) => {
        const first = p.sessions[0]!
        const cached = state.recaps[p.projectId]
        return {
          id: p.projectId,
          name: p.name,
          time: activityTimeLabel(first.time, minute),
          text: cached?.text ?? (first.preview || first.status),
          sessionId: first.id,
          title: first.title,
          sessions: byProject.get(p.projectId) ?? [],
          hasRecap: !!cached,
          stale: cached?.revision !== revision(p)
        }
      }),
    [recent, state.recaps, byProject, minute]
  )
  const history = useMemo(() => state.history && usageHistoryView(state.history), [state.history])
  const turns = useMemo(() => state.turns.map((turn) => ({ ...turn, time: messageTime(turn.atMs) })), [state.turns])
  const view: DashboardView = {
    ...state,
    localEnvironmentId,
    turns,
    rows,
    cards,
    history,
    catalogs,
    model: selection ? state.model : '',
    effort: selection?.effort,
    error: state.storageError ?? state.error,
    usage,
    date: new Date(now).toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' })
  }
  return (
    <Dashboard
      rememberLayout
      notice={
        actionError ? <ActionErrorNotice error={actionError} onDismiss={controller.dismissActionError} /> : undefined
      }
      view={view}
      actions={{
        open,
        refresh,
        retry: flow.retry,
        retryUsage: flow.usage,
        update: flow.update,
        setEffort: flow.setEffort,
        selectProject: flow.selectProject,
        foldUsage: flow.foldUsage,
        ask: (q, focusSuggestion) =>
          selection && void flow.ask(selection, q, projects, { focusSuggestion, resume, recent }),
        write: (direct) => selection && void flow.write(selection, direct),
        send: flow.send,
        cancel: flow.cancel,
        clear: flow.clear,
        undo: flow.undo,
        addNote: flow.addNote,
        removeNote: flow.removeNote
      }}
    />
  )
}
