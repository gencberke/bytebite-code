// The live Dashboard with isolated sample interactions.
import { useState, type ReactNode } from 'react'
import { dashboardProject } from '@/lib/dashboard-layout'
import { Button } from '@/components/ui/button'
import { Dashboard } from './dashboard'
import { sampleActions, directionSample as sample, sampleTurn, recaps } from './dashboard-samples'
import type { DashboardActions, DashboardView } from './dashboard-view'

export function DashboardStudy({ initial, notice }: { initial?: Partial<DashboardView>; notice?: ReactNode }) {
  const [view, setView] = useState<DashboardView>({ ...sample, ...initial })
  const [message, setMessage] = useState('')
  const update = (change: Partial<DashboardView>) => {
    setView((current) => ({ ...current, ...change }))
    setMessage('')
  }
  const actions: DashboardActions = {
    ...sampleActions,
    update,
    open: (id) => {
      const row = sample.rows.find((r) => r.id === id)
      setMessage(row ? row.title + ' · ' + row.preview : '')
    },
    selectProject: (selectedProject) =>
      update({
        selectedProject,
        opened: [
          ...view.opened.filter((recap) => recap.before < view.turns.length),
          ...(selectedProject ? [{ projectId: selectedProject, before: view.turns.length }] : [])
        ]
      }),
    foldUsage: (usageFolded) => update({ usageFolded }),
    setEffort: (effort) => update({ effort }),
    clear: () => update({ turns: [], opened: [], selectedProject: undefined, prompt: '' }),
    refresh: () => setMessage('Sample recaps are up to date.'),
    ask: (question) => {
      const project = dashboardProject(
        view,
        view.cards.map((card) => card.id)
      )
      const selected = recaps.find((r) => r.project === project) ?? recaps[0]!
      const answer =
        question === sampleTurn.question
          ? sampleTurn.answer
          : question === sample.suggestions[1]
            ? recaps[2]!.text
            : question === sample.suggestions[2]
              ? recaps[1]!.text
              : selected.text.split('\n\n').at(-1)!
      update({
        turns: [...view.turns, { question, answer, time: '9:41 AM', sessionId: selected.project }],
        prompt: question === view.prompt ? '' : view.prompt
      })
    },
    addNote: (note) => {
      update({ notes: [...view.notes, note] })
      return true
    },
    removeNote: (note) => update({ notes: view.notes.filter((value) => value !== note) }),
    write: (direct) => (direct ? setMessage('Preview only. No message was sent.') : update({ draft: view.prompt })),
    send: () => setMessage('Preview only. No message was sent.')
  }
  return (
    <div className="surface-panel @container relative flex h-full min-h-0 w-full flex-col overflow-hidden text-foreground">
      <Dashboard view={view} actions={actions} notice={notice} />
      {message && (
        <Button
          className="absolute inset-x-4 bottom-4 mx-auto h-auto max-w-full whitespace-normal"
          onClick={() => setMessage('')}
        >
          {message} ×
        </Button>
      )}
    </div>
  )
}
