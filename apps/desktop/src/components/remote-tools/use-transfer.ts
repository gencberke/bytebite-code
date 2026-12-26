import { useLayoutEffect, useRef, useState } from 'react'
import { message } from '@/lib/remote-transfer-binary'
import type { ToolProps } from './tool-actions'
import { Transfer, remember, restore, ticketKey, type Progress, type Ticket } from './transfer'

export function useTransfer(props: ToolProps, onUpload: () => void) {
  const { peer, sessionId } = props
  const { io, online } = peer
  const key = ticketKey(props)
  const [ticket, setTicket] = useState<Ticket | null>(() => {
    const previous = restore(key)
    return previous && peer.scopes.includes(previous.upload ? 'fileWrite' : 'fileRead') ? previous : null
  })
  const [item, setItem] = useState<Progress | null>(null)
  const [replacement, setReplacement] = useState<{ path: string; size: number } | null>(null)
  const decision = useRef<((answer: boolean) => void) | null>(null)
  function decide(answer: boolean) {
    decision.current?.(answer)
    decision.current = null
    setReplacement(null)
  }
  const [phase, setPhase] = useState('')
  const [error, setError] = useState('')
  const [saved, setSaved] = useState<{ path: string; blob?: Blob } | null>(null)
  const active = useRef<AbortController | null>(null)
  const partial = useRef<Uint8Array<ArrayBuffer> | null>(null)
  const current = useRef<Progress | null>(null)
  const pending = useRef(ticket)

  function report(next: Progress) {
    current.current = next
    setItem(next)
    if (pending.current?.transferId === next.transferId) return
    pending.current = { transferId: next.transferId, upload: next.upload }
    setTicket(pending.current)
    remember(key, pending.current)
  }

  function forget() {
    remember(key, null)
    pending.current = null
    current.current = null
    partial.current = null
    setItem(null)
    setTicket(null)
    setPhase('')
  }

  function pause() {
    decide(false)
    active.current?.abort()
    active.current = null
    setPhase('')
  }

  async function run(operation: (transfer: Transfer) => Promise<{ path: string; blob?: Blob } | null>) {
    if (!online || active.current) return
    const controller = new AbortController()
    active.current = controller
    setError('')
    setSaved(null)
    setPhase('Checking transfer')
    const transfer = new Transfer(
      props,
      controller.signal,
      (next) => {
        if (transfer.bytes) partial.current = transfer.bytes
        report(next)
      },
      setPhase,
      (path, size) =>
        new Promise<boolean>((resolve) => {
          decision.current = resolve
          setReplacement({ path, size })
          setPhase('Confirm replacement')
        })
    )
    try {
      const result = await operation(transfer)
      if (controller.signal.aborted || !result) return
      forget()
      setSaved(result)
      if (!result.blob) onUpload()
    } catch (e) {
      if (!controller.signal.aborted) setError(message(e))
    } finally {
      if (active.current === controller) {
        active.current = null
        setPhase('')
      }
    }
  }

  function check() {
    const id = pending.current
    if (!id) return
    void run(async (transfer) => {
      const status = await transfer.status(id)
      const existing = current.current
      if (
        existing &&
        (existing.path !== status.path || existing.sha256 !== status.sha256 || existing.size !== status.size)
      ) {
        throw new Error('The source or destination changed. Cancel this transfer.')
      }
      report(
        status.upload
          ? status
          : { ...status, offset: partial.current && existing ? Math.min(existing.offset, status.offset) : 0 }
      )
      return null
    })
  }

  useLayoutEffect(() => {
    setReplacement(null)
    setPhase('')
    if (online && pending.current) check()
    return () => {
      decision.current?.(false)
      decision.current = null
      active.current?.abort()
      active.current = null
    }
  }, [online, io, key])

  async function cancel() {
    const id = pending.current
    pause()
    forget()
    setError('')
    if (!id) return
    if (!online) {
      setError('Local transfer canceled. The offline host will discard its copy after 15 minutes of inactivity.')
      return
    }
    const controller = new AbortController()
    active.current = controller
    setPhase('Canceling')
    try {
      const reply = await io({ kind: 'transferCancel', sessionId, ...id })
      if (reply.kind !== 'ok') throw new Error('Transfer cancellation not acknowledged.')
    } catch {
      if (!controller.signal.aborted)
        setError('Cancellation not confirmed. Refresh the folder to check the destination.')
    } finally {
      if (active.current === controller) {
        active.current = null
        setPhase('')
      }
    }
  }

  return {
    item,
    ticket,
    phase,
    error,
    saved,
    replacement,
    decide,
    busy: !!phase,
    check,
    pause,
    cancel,
    clear: () => {
      setSaved(null)
      setError('')
    },
    upload: (file: File, path: string) => run((t) => t.upload(file, path, current.current ?? undefined)),
    download: (path: string) => run((t) => t.download(path, partial.current, current.current ?? undefined))
  }
}
