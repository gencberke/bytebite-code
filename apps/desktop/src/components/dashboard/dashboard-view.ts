import type { DashboardDisplay } from '@/lib/dashboard-layout'
import type { ModelView } from '@/components/composer/composer-view'
import type { ProviderInstanceView } from '@/components/new-session/new-session-view'
import type { SessionState } from '@/components/session-list/session-list-view'
import type { UsageView } from '@/components/usage/usage-limits-view'
import type { UsageHistoryView } from '@/components/usage/usage-page-view'

export const layoutOptions = {
  overview: { label: 'Balanced', help: 'See recent projects, chat, sessions and usage together.' },
  priorities: { label: 'Priorities', help: 'See sessions that need you first, with expandable recaps below.' },
  reading: {
    label: 'Reading & chat',
    help: 'Read one project beside the shared chat. Switch to sessions or usage as needed.'
  }
}

export const filters = ['All', 'Needs you', 'To review', 'Working', 'Done'] as const
export type DashboardRow = {
  id: string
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
}
export type DashboardView = DashboardDisplay & {
  date: string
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
  turns: { question: string; answer: string; notes?: string[] }[]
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
  open: (id: string) => void
  refresh: () => void
  retry: () => void
  retryUsage: () => void
  setFocus: (project?: string) => void
  selectProject: (project?: string) => void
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
