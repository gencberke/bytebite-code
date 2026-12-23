// GEN-356 · the live layouts with isolated sample interactions.
import { useState } from 'react'
import { dashboardProject, type DashboardLayout } from '@/lib/dashboard-layout'
import { Button } from '@/components/ui/button'
import { Dashboard } from './dashboard'
import { SettingsPage } from '@/components/settings/settings-page'
import { DashboardSettings } from './dashboard-settings'
import { sampleActions, directionSample as sample, sampleTurn, recaps } from './dashboard-samples'
import type { DashboardActions, DashboardView } from './dashboard-view'

export function DashboardStudy({
  direction,
  withReply = false,
  onLayoutChange,
  onCloseSettings
}: {
  direction: DashboardLayout
  onLayoutChange?: (layout: DashboardLayout) => void
  withReply?: boolean
  onCloseSettings?: () => void
}) {
  const [minutes, setMinutes] = useState(0)
  const [shared, setView] = useState<DashboardView>(() => ({ ...sample, turns: withReply ? [sampleTurn] : [] }))
  const view = { ...shared, layout: direction }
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
    selectProject: (selectedProject) => update({ selectedProject }),
    setFocus: (focusProject) => update({ focusProject, ...(focusProject ? { selectedProject: focusProject } : {}) }),
    setEffort: (effort) => update({ effort }),
    clear: () => update({ turns: [], prompt: '' }),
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
      update({ turns: [...view.turns, { question, answer }], prompt: question === view.prompt ? '' : view.prompt })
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
      {onCloseSettings && (
        <SettingsPage pageId="dashboard" pages={['dashboard']} onPageChange={() => {}} onClose={onCloseSettings}>
          <DashboardSettings
            view={view}
            actions={{
              ...actions,
              setLayout: (layout) => {
                update({ focusProject: undefined })
                onLayoutChange?.(layout)
              }
            }}
            minutes={minutes}
            onChange={setMinutes}
          />
        </SettingsPage>
      )}
      <div className={onCloseSettings ? 'hidden' : 'contents'}>
        <Dashboard view={view} actions={actions} />
      </div>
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
