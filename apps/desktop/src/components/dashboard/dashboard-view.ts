import type { DashboardDisplay } from '@/lib/dashboard-layout'
import type { ModelView } from '@/components/composer/composer-view'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import type { SessionDevice, SessionState } from '@/components/session-list/session-list-view'
import type { UsageView } from '@/components/usage/usage-limits-view'
import type { UsageHistoryView } from '@/components/usage/usage-page-view'

export const layoutOptions = {
  overview: { label: 'Overview', help: 'Chat beside recent projects, sessions and usage.' },
  reading: { label: 'Reading & chat', help: 'Read a project’s full recap above sessions and usage while you chat.' }
}

export const filters = ['All', 'Needs you', 'To review', 'Working', 'Done'] as const
export type DashboardRow = {
  id: string
  /** The computer that owns the Session; absent in single-computer fixtures. */
  environmentId?: string
  /** Named once the Dashboard can show more than this computer's Sessions. */
  device?: SessionDevice
  title: string
  project?: string
  state: SessionState
  time: string
  preview?: string
  group: Exclude<(typeof filters)[number], 'All'>
}
export type DashboardCard = {
  id: string
  name: string
  time: string
  text: string
  sessionId: string
  title: string
  stale: boolean
  hasRecap: boolean
  sessions: DashboardRow[]
}
export type DashboardView = DashboardDisplay & {
  date: string
  /** The local computer's environment id when rows can come from several computers. */
  localEnvironmentId?: string
  rows: DashboardRow[]
  cards: DashboardCard[]
  usage: UsageView | ((nowMs: number) => UsageView)
  history?: UsageHistoryView
  usageError?: string
  catalogs: (ProviderInstanceView & { models: (ModelView & { choiceId: string; defaultEffort: string })[] })[]
  model: string
  effort?: string
  notes: string[]
  suggestions: string[]
  turns: { question: string; answer: string; time: string; notes?: string[]; sessionId?: string }[]
  /** Recaps shown in Overview's conversation, each before the exchange at its index. */
  opened: { projectId: string; before: number }[]
  /** The question being answered. */
  asking?: string
  busy?: string
  error?: string
  pending?: { sessionId: string; text: string }
  receipt?: { id: string; label: string }
  prompt: string
  target: string
  draft: string
  undo?: string
}
export type DashboardActions = {
  open: (id: string, environmentId?: string) => void
  refresh: () => void
  retry: () => void
  retryUsage: () => void
  selectProject: (project?: string) => void
  foldUsage: (folded: boolean) => void
  setEffort: (effort: string) => void
  update: (change: Partial<Pick<DashboardView, 'prompt' | 'target' | 'draft' | 'model'>>) => void
  ask: (question: string, focusSuggestion?: boolean) => void
  clear: () => void
  undo: () => void
  cancel: () => void
  addNote: (note: string) => boolean
  removeNote: (note: string) => void
  write: (send: boolean) => void
  send: () => void
}
