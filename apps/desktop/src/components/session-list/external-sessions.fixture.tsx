import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { defineFixture } from '@/fixtures/define-fixture'
import { ExternalSessionsDialog } from './external-sessions-dialog'
import {
  sampleEmptySessions,
  samplePartialSessions,
  sampleRecentSessions,
  sampleUnavailableSessions
} from './external-sessions-samples'
import type { ExternalSessionsPreviewStep, ExternalSessionsView } from './external-sessions-view'

/** Pending GEN-79 proposal. Every row and action stays within the fixture. */
function ExternalSessionsDemo({
  view,
  initialStep = 'review',
  initialSelection = []
}: {
  view: ExternalSessionsView
  initialStep?: ExternalSessionsPreviewStep
  initialSelection?: string[]
}) {
  const [open, setOpen] = useState(true)
  const [step, setStep] = useState(initialStep)
  const [selection, setSelection] = useState(initialSelection)

  return (
    <div className="p-6">
      <ExternalSessionsDialog
        view={view}
        open={open}
        trigger={<Button variant="outline">Open sample import</Button>}
        step={step}
        selection={selection}
        onOpenChange={(nextOpen) => {
          if (nextOpen) {
            setStep('review')
            setSelection([])
          }
          setOpen(nextOpen)
        }}
        onSelectionChange={setSelection}
        onStepChange={setStep}
      />
    </div>
  )
}

export const review = defineFixture({ render: () => <ExternalSessionsDemo view={sampleRecentSessions} /> })
export const partial = defineFixture({ render: () => <ExternalSessionsDemo view={samplePartialSessions} /> })
export const empty = defineFixture({ render: () => <ExternalSessionsDemo view={sampleEmptySessions} /> })
export const unavailable = defineFixture({ render: () => <ExternalSessionsDemo view={sampleUnavailableSessions} /> })
export const confirmation = defineFixture({
  render: () => (
    <ExternalSessionsDemo
      view={sampleRecentSessions}
      initialStep="confirm"
      initialSelection={['sample-sorting', 'sample-loading']}
    />
  )
})
