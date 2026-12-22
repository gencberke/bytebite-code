import type { DashboardActions, DashboardRow, DashboardView } from './dashboard-view'
import { sampleHistory } from '@/components/usage/usage-samples'
import { providerUsage } from '@/components/status-bar/status-bar-samples'

const noop = () => undefined
export const sampleActions: DashboardActions = {
  open: noop,
  refresh: noop,
  retry: noop,
  retryUsage: noop,
  update: noop,
  setFocus: noop,
  setEffort: noop,
  ask: noop,
  clear: noop,
  undo: noop,
  cancel: noop,
  addNote: () => false,
  removeNote: noop,
  write: noop,
  send: noop
}
const names = ['bytebite-code', 'ledger-api', 'thesis-notes', 'portfolio']
const titles = [
  'PTY backpressure test',
  'Add idempotency keys to payments',
  'Outline chapter 3',
  'Polish the project index'
]
const descriptions = [
  'The PTY reader now pauses when output builds up. The IPC tests need your approval.',
  'Idempotency keys are in place. The flaky settlement test now uses a fixed clock.',
  'The literature review is underway. Chapter 3 is blocked because its project folder is missing.',
  'Two new case studies are on the project index.'
]
const cards = names.map((name, i) => ({
  id: name,
  name,
  time: ['now', '2m', '4m', '2d'][i]!,
  text: descriptions[i]!,
  sessionId: name,
  title: titles[i]!,
  stale: false
}))
export const sampleDashboard: DashboardView = {
  date: 'Tuesday, December 22',
  cards,
  rows: cards.map((card, i) => ({
    id: card.id,
    title: card.title,
    project: card.name,
    time: card.time,
    preview: card.text,
    state: i === 1 ? 'needs-approval' : i === 2 ? 'error' : 'done',
    group: i === 0 ? 'To review' : i === 3 ? 'Done' : 'Needs you'
  })),
  usage: providerUsage,
  history: { ...sampleHistory, buckets: sampleHistory.buckets.slice(-7) },
  model: 'sonnet',
  effort: 'medium',
  catalogs: [
    {
      id: 'claude',
      provider: { name: 'Claude', mark: 'claude' },
      models: [
        {
          id: 'sonnet',
          choiceId: 'sonnet',
          label: 'Sonnet 5.5',
          defaultEffort: 'medium',
          effortLevels: [
            { id: 'low', label: 'Low' },
            { id: 'medium', label: 'Medium' },
            { id: 'high', label: 'High' }
          ]
        }
      ]
    }
  ],
  prompt: '',
  draft: '',
  target: '',
  notes: ['Thesis draft is due January 15.', 'ledger-api ships behind a flag until the audit.'],
  suggestions: ['Is the PTY fix ready to merge?', 'What needs my approval?', 'Why is Chapter 3 blocked?'],
  turns: []
}

// Pending GEN-356 comparisons share the same seven sessions.
export const recaps = [
  {
    title: 'Prevent duplicate payments',
    project: 'ledger-api',
    time: '2m',
    state: 'needs-approval',
    group: 'Needs you',
    preview: 'Waiting for permission to list pending migrations.',
    text: 'Payment retries now reuse the original idempotency key. Replaying the same request returns the first receipt without creating a second charge.\n\nThe settlement test failed when it crossed midnight. It now uses a fixed clock and passed in three consecutive runs. The team also added a case for two retries arriving at the same time.\n\nThe migration check is waiting for approval. It will list pending changes without applying them. Keep the feature behind its flag until the audit is complete.'
  },
  {
    title: 'Stabilize terminal output',
    project: 'bytebite-code',
    time: '18m',
    state: 'done',
    group: 'To review',
    preview: 'The slow reader tests passed. Review the patch.',
    text: 'The terminal now pauses its reader when output builds up. The stress test finished without dropping output.\n\nA second run covered cancellation while a slow reader was still catching up. The last patch is ready for review.'
  },
  {
    title: 'Outline chapter 3',
    project: 'thesis-notes',
    time: '1h',
    state: 'error',
    group: 'Needs you',
    preview: 'The interview folder could not be found.',
    text: 'Chapter three now links the interview themes to the research questions. Two source references are still missing.\n\nThe interview folder moved during the cleanup. Restore its path before checking the last two citations.'
  }
] satisfies (Omit<DashboardRow, 'id'> & { text: string })[]

const directionCards = recaps.map(({ project, text, title, time }) => ({
  id: project,
  sessionId: project,
  name: project,
  text,
  time,
  title,
  stale: false
}))
const rows: DashboardRow[] = [
  ...recaps.map((r) => ({ ...r, id: r.project })),
  {
    id: 'index',
    project: 'bytebite-code',
    title: 'Refresh the workspace index',
    time: '1h',
    state: 'working',
    group: 'Working',
    preview: 'Indexing new files and checking renamed folders.'
  },
  {
    id: 'retry',
    project: 'ledger-api',
    title: 'Cover concurrent retries',
    time: '2h',
    state: 'done',
    group: 'Done',
    preview: 'Both requests returned the same receipt.'
  },
  {
    id: 'appendix',
    project: 'thesis-notes',
    title: 'Organize appendix references',
    time: '3h',
    state: 'done',
    group: 'Done',
    preview: 'All appendix links resolve.'
  },
  {
    id: 'theme',
    project: 'bytebite-code',
    title: 'Review contrast in dark mode',
    time: '4h',
    state: 'done',
    group: 'Done',
    preview: 'Adjusted the inactive tab labels.'
  }
]
export const sampleTurn = {
  question: 'What needs my approval?',
  answer:
    'The payments session wants to list pending migrations. It won’t apply them. The retry tests have passed, so this is the last check before review.',
  notes: [sampleDashboard.notes[1]!]
}
const buckets = sampleHistory.buckets.slice(-7)
export const directionSample: DashboardView = {
  ...sampleDashboard,
  cards: directionCards,
  rows,
  history: {
    ...sampleHistory,
    buckets: buckets.map((bucket, day) => ({ ...bucket, startMs: new Date(2026, 11, 16 + day).getTime() })),
    costUsd: buckets.reduce((total, b) => total + b.costUsd, 0),
    tokens: { ...sampleHistory.tokens, total: buckets.reduce((total, b) => total + b.tokens, 0) }
  },
  suggestions: [sampleTurn.question, 'Why is Chapter 3 blocked?', 'What can I review?']
}
