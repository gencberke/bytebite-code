import { defineFixture } from '@/fixtures/define-fixture'
import { Dashboard } from './dashboard'
import type { DashboardView } from './dashboard-view'
import { sampleActions as actions, sampleDashboard as view } from './dashboard-samples'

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
  focusProject: view.cards[0]!.id,
  cards: view.cards.map((card, i) =>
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
