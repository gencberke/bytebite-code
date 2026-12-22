import { useEffect, useRef, useState } from 'react'
import { ExternalSessionsDialog } from '@/components/session-list/external-sessions-dialog'
import type {
  ExternalSessionsView,
  ExternalSessionsPreviewStep
} from '@/components/session-list/external-sessions-view'
import { Button } from '@/components/ui/button'

export function ImportSession({
  preview,
  project,
  importSession,
  profile,
  provider,
  onOpen
}: {
  preview: () => Promise<Pick<ExternalSessionsView, 'history'> & { notice: string }>
  project: string
  profile: string
  provider: ExternalSessionsView['provider']
  importSession: (revision: string) => Promise<string>
  onOpen: (id: string) => Promise<void>
}) {
  const [open, setOpen] = useState(false)
  const [step, setStep] = useState<ExternalSessionsPreviewStep>('review')
  const [selection, setSelection] = useState<string[]>([])
  const [history, setHistory] = useState<ExternalSessionsView['history']>({ kind: 'loading' })
  const [notice, setNotice] = useState<string>()
  const [error, setError] = useState<string>()
  const [busy, setBusy] = useState(false)
  const generation = useRef(0)
  useEffect(
    () => () => {
      generation.current++
    },
    []
  )
  const show = (value: boolean) => {
    if (busy) return
    const ticket = ++generation.current
    setOpen(value)
    if (!value) return
    setHistory({ kind: 'loading' })
    setSelection([])
    setNotice(undefined)
    setError(undefined)
    setStep('review')
    void preview()
      .then((result) => {
        if (generation.current !== ticket) return
        setNotice(result.notice)
        setHistory(result.history)
      })
      .catch((reason) => {
        if (generation.current === ticket) setHistory({ kind: 'unavailable', reason: String(reason) })
      })
  }
  const confirm = async (next: ExternalSessionsPreviewStep) => {
    if (next !== 'confirmed') {
      setStep(next)
      return
    }
    const revision = selection[0]
    if (!revision || busy) return
    const ticket = generation.current
    setBusy(true)
    setError(undefined)
    try {
      const id = await importSession(revision)
      if (ticket === generation.current) {
        setOpen(false)
        await onOpen(id)
      }
    } catch (reason) {
      if (ticket === generation.current) setError(String(reason))
    } finally {
      if (ticket === generation.current) setBusy(false)
    }
  }
  return (
    <ExternalSessionsDialog
      view={{ project, profile, provider, history }}
      live={{ notice, error, busy }}
      open={open}
      trigger={
        <Button size="xs" variant="ghost">
          Import session
        </Button>
      }
      step={step}
      selection={selection}
      onOpenChange={show}
      onSelectionChange={setSelection}
      onStepChange={(next) => void confirm(next)}
    />
  )
}
