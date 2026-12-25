import { useCallback, useMemo, useSyncExternalStore } from 'react'
import { useDashboardRefresh } from '@/app/use-dashboard-refresh'
import { dashboardExcerpt, dashboardFor, revision, type SummaryInput } from '@/app/dashboard'
import type { SessionController } from '@/app/session-controller'
import { ActionErrorNotice } from '@/components/session-timeline/state-notices'
import type { DashboardSource } from '@/app-source/dashboard-source'
import type { ProviderState } from '@/app-source/provider-source'
import { Dashboard } from '@/components/dashboard/dashboard'
import type { DashboardRow, DashboardView } from '@/components/dashboard/dashboard-view'
import { sessionStateLabel } from '@/components/session-list/session-list-view'
import { activityTimeLabel } from '@/components/session-list/session-list-wording'
import { usePresentationTimeUntilChange } from '@/lib/presentation-clock'
import { listedSessions, sessionRow } from './session-list-mapping'
import { usageView } from './usage-limits-mapping'
import { usageHistoryView } from './usage-history-mapping'
import { subscribeToNothing } from './session-background-tasks'
import { useDashboardModels } from './dashboard-preferences'
import { messageTime } from './timeline-mapping'

type Connection = { controller: SessionController; source: DashboardSource }
export function DashboardScreen({
  controller,
  source,
  providers,
  covered,
  onSelect
}: Connection & { providers?: ProviderState; covered: boolean; onSelect: (id: string) => void }) {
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
  const { rows, projects, byProject } = useMemo(() => {
    const names = new Map(sidebar.projects.map((p) => [p.id, p.name]))
    const groups = new Map<string, SummaryInput>()
    const byProject = new Map<string, DashboardRow[]>()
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
        const item: DashboardRow = {
          id: s.id,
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
        return item
      })
    return { rows, projects: [...groups.values()], byProject }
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
