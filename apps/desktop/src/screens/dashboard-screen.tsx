import { useCallback, useMemo, useSyncExternalStore } from 'react'
import { useDashboardRefresh } from '@/app/use-dashboard-refresh'
import { dashboardExcerpt, dashboardFor, revision, type SummaryInput } from '@/app/dashboard'
import type { SessionController } from '@/app/session-controller'
import type { DashboardSource } from '@/app-source/dashboard-source'
import type { ProviderState } from '@/app-source/provider-source'
import { effortLabel } from '@/components/composer/effort-wording'
import { providerMark } from './provider-mapping'
import { Dashboard } from '@/components/dashboard/dashboard'
import { DashboardSettings } from '@/components/dashboard/dashboard-settings'
import type { DashboardRow, DashboardView } from '@/components/dashboard/dashboard-view'
import { sessionStateLabel } from '@/components/session-list/session-list-view'
import { activityTimeLabel } from '@/components/session-list/session-list-wording'
import { usePresentationTimeUntilChange } from '@/lib/presentation-clock'
import { listedSessions, sessionRow } from './session-list-mapping'
import { usageView } from './usage-limits-mapping'
import { usageHistoryView } from './usage-history-mapping'
import { subscribeToNothing } from './session-background-tasks'

type Connection = { controller: SessionController; source: DashboardSource }
function useDashboardModels(providers: ProviderState | undefined, state: Pick<DashboardView, 'model' | 'effort'>) {
  const catalogs = useMemo(
    () =>
      providers?.instances
        .filter(
          (instance) =>
            instance.dashboardGeneration &&
            instance.status === 'ready' &&
            !instance.catalogStale &&
            !instance.titleUnavailableReason &&
            instance.models.length
        )
        .map((instance) => ({
          id: instance.id,
          name: instance.name,
          provider: { ...providerMark(instance.provider), branded: true },
          models: instance.models.map((m) => ({
            id: m.id,
            label: m.label,
            choiceId: JSON.stringify([instance.id, m.id]),
            defaultEffort: m.defaultEffort,
            effortLevels: m.efforts.map((id) => ({ id, label: effortLabel(id) }))
          }))
        })) ?? [],
    [providers]
  )
  const selection = useMemo(() => {
    for (const catalog of catalogs) {
      const model = catalog.models.find((m) => m.choiceId === state.model)
      if (model)
        return {
          providerInstance: catalog.id,
          model: model.id,
          effort: model.effortLevels.find((level) => level.id === state.effort)?.id ?? model.defaultEffort
        }
    }
  }, [catalogs, state.model, state.effort])
  return { catalogs, selection }
}

export function DashboardPreferences({ controller, source, providers }: Connection & { providers?: ProviderState }) {
  const flow = dashboardFor(controller, source)
  const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
  const { catalogs, selection } = useDashboardModels(providers, state)
  return (
    <DashboardSettings
      view={{
        catalogs,
        model: selection ? state.model : '',
        effort: selection?.effort,
        busy: state.busy,
        layout: state.layout,
        selectedProject: state.selectedProject,
        focusProject: state.focusProject
      }}
      actions={flow}
      minutes={state.interval}
      onChange={flow.configure}
      error={state.storageError}
    />
  )
}

export function DashboardScreen({
  controller,
  source,
  providers,
  covered,
  onSelect
}: Connection & { providers?: ProviderState; covered: boolean; onSelect: (id: string) => void }) {
  const flow = dashboardFor(controller, source)
  const state = useSyncExternalStore(flow.view.subscribe, flow.view.read)
  const limits = providers?.usageLimits
  const instances = providers?.instances
  const usage = useCallback((time: number) => usageView(limits ?? [], instances ?? [], time), [limits, instances])
  const now = usePresentationTimeUntilChange((time) => time - (time % 60_000) + 60_000)
  const minute = now - (now % 60_000)
  const sidebar = useSyncExternalStore(controller.sidebar.subscribe, controller.sidebar.read)
  const tasks = controller.source.backgroundTasks
  const background = useSyncExternalStore(tasks?.subscribe ?? subscribeToNothing, () => tasks?.backgroundTaskSessions())
  const { rows, projects } = useMemo(() => {
    const names = new Map(sidebar.projects.map((p) => [p.id, p.name]))
    const groups = new Map<string, SummaryInput>()
    const rows = listedSessions(sidebar.sessions)
      .filter((s) => !s.archive)
      .sort((a, b) => b.lastActivityAtMs - a.lastActivityAtMs)
      .map((s): DashboardRow => {
        const row = sessionRow(s, background?.get(s.id))
        const project = s.projectId ? names.get(s.projectId) : undefined
        const group =
          row.state === 'working' || row.state === 'background'
            ? 'Working'
            : row.state === 'done'
              ? s.unread
                ? 'To review'
                : 'Done'
              : 'Needs you'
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
        return {
          id: s.id,
          title: s.title,
          time: activityTimeLabel(row.lastActivityAtMs, minute),
          preview: row.preview,
          project,
          state: row.state,
          group
        }
      })
    return { rows, projects: [...groups.values()] }
  }, [sidebar.sessions, sidebar.projects, background, minute])
  const recentCount = projects.findIndex((p) => p.sessions[0]!.time < now - 7 * 86400000)
  const recent = useMemo(() => (recentCount < 0 ? projects : projects.slice(0, recentCount)), [projects, recentCount])
  const { catalogs, selection } = useDashboardModels(providers, state)
  const resume =
    providers?.instances.find((instance) => instance.id === selection?.providerInstance)?.provider === 'Antigravity'
  const { open, refresh } = useDashboardRefresh(controller, flow, state, selection, recent, covered, onSelect)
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
          stale: cached?.revision !== revision(p)
        }
      }),
    [recent, state.recaps, minute]
  )
  const history = useMemo(() => state.history && usageHistoryView(state.history), [state.history])
  const view: DashboardView = {
    ...state,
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
      view={view}
      actions={{
        open,
        refresh,
        retry: flow.retry,
        retryUsage: flow.usage,
        update: flow.update,
        setEffort: flow.setEffort,
        setFocus: flow.setFocus,
        selectProject: flow.selectProject,
        ask: (q, focusSuggestion) => selection && void flow.ask(selection, q, projects, { focusSuggestion, resume }),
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
