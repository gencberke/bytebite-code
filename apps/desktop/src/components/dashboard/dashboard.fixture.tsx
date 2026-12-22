import { defineFixture } from '@/fixtures/define-fixture'
import { Dashboard } from './dashboard'
import type { DashboardActions, DashboardView } from './dashboard-view'
import { sampleHistory } from '@/components/usage/usage-samples'
import { providerUsage } from '@/components/status-bar/status-bar-samples'

const noop = () => undefined
const actions: DashboardActions = {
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
const view: DashboardView = {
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
const preview = (state: DashboardView) =>
  defineFixture({
    width: 1014,
    render: () => (
      <div className="surface-panel flex h-192">
        <Dashboard view={state} actions={actions} />
      </div>
    )
  })
export const overview = preview(view)
export const conversation = preview({
  ...view,
  turns: [
    {
      question: 'What needs my approval?',
      answer:
        'The payments session wants to list pending migrations. It will not apply them. Keep the feature behind its flag until the audit.'
    }
  ]
})

export const focus = preview({
  ...view,
  focusProject: names[0],
  cards: cards.map((card, i) =>
    i
      ? card
      : {
          ...card,
          text:
            card.text +
            ' The second stress run finished without dropped output. The team still needs to check slow readers and cancellation before the change ships.'
        }
  )
})
