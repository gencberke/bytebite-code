import { useEffect, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import { ExternalSessionsDialog } from './external-sessions-dialog'
import type { ExternalSessionsView, ExternalSessionsPreviewStep, ExternalConversation } from './external-sessions-view'

type Source = { id: string; name: string; provider: ExternalSessionsView['provider'] }
type Conversation = ExternalConversation & { modified: number }
type Match = Conversation & { origin: Source }

function sourceLabel(source: Source) {
  return source.name === source.provider.name ? source.name : source.provider.name + ' · ' + source.name
}

// A folder scan cannot be interrupted mid-read. Serialize preview and
// admission across dialog remounts, dropping expired requests before I/O.
let historyQueue = Promise.resolve()
function readHistory<T>(current: () => boolean, read: () => Promise<T>) {
  const result = historyQueue.then(() => (current() ? read() : undefined))
  historyQueue = result.then(
    () => undefined,
    () => undefined
  )
  return result
}

export function ImportSession({
  preview,
  project,
  importSession,
  sources,
  onOpen
}: {
  preview: (instance: string) => Promise<{ conversations: Conversation[]; notices: string[] }>
  project: string
  sources: Source[]
  importSession: (instance: string, revision: string) => Promise<string>
  onOpen: (id: string) => Promise<void>
}) {
  const [open, setOpen] = useState(false)
  const [step, setStep] = useState<ExternalSessionsPreviewStep>('review')
  const [selection, setSelection] = useState<string[]>([])
  const [matches, setMatches] = useState<Match[]>([])
  const [scanning, setScanning] = useState(false)
  const [unavailable, setUnavailable] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState<string>()
  const [busy, setBusy] = useState(false)
  const generation = useRef(0)
  useEffect(
    () => () => {
      generation.current++
    },
    []
  )
  const selected = matches.find((item) => item.id === selection[0])
  const scan = async () => {
    const ticket = ++generation.current
    setMatches([])
    setSelection([])
    setError(undefined)
    setStep('review')
    setScanning(true)
    let readable = false
    const found: Match[] = []
    const notices: string[] = []
    // Each preview has its own disk and memory budget. Never fan out or start
    // another read after the user closes the dialog.
    for (const origin of sources) {
      const source = sourceLabel(origin)
      setNotice([...notices, 'Checking ' + source + '…'].join(' '))
      try {
        const result = await readHistory(
          () => generation.current === ticket,
          () => preview(origin.id)
        )
        if (!result || generation.current !== ticket) return
        readable = true
        for (const item of result.conversations) found.push({ ...item, origin, source })
        for (const notice of result.notices) notices.push(source + ' · ' + notice)
        setMatches([...found].sort((a, b) => b.modified - a.modified))
      } catch {
        if (generation.current !== ticket) return
        notices.push('Couldn’t read ' + source + '.')
      }
    }
    setNotice(notices.join(' '))
    setUnavailable(!readable)
    setScanning(false)
  }
  const show = (value: boolean) => {
    if (busy) return
    setOpen(value)
    if (value) void scan()
    else generation.current++
  }
  const confirm = async (next: ExternalSessionsPreviewStep) => {
    if (next !== 'confirmed') {
      setStep(next)
      return
    }
    if (!selected || busy || error) return
    const ticket = ++generation.current
    setBusy(true)
    try {
      const id = await readHistory(
        () => generation.current === ticket,
        () => importSession(selected.origin.id, selected.id)
      )
      if (id && ticket === generation.current) {
        setOpen(false)
        await onOpen(id)
      }
    } catch (reason) {
      if (ticket === generation.current) setError(String(reason))
    } finally {
      if (ticket === generation.current) setBusy(false)
    }
  }
  const origin = selected?.origin ?? sources[0]!
  return (
    <ExternalSessionsDialog
      view={{
        project,
        profile: origin.name,
        provider: origin.provider,
        history: matches.length
          ? { kind: 'recent', conversations: matches }
          : scanning
            ? { kind: 'loading' }
            : unavailable
              ? { kind: 'unavailable', reason: 'Check profile folders in Settings, then refresh.' }
              : { kind: 'empty' }
      }}
      live={{ notice, error, busy, scanning, sources: sources.map(sourceLabel).join(', '), refresh: () => void scan() }}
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
