import { useCallback, useEffect, useRef, useState } from 'react'
import { readHistory } from '@/lib/external-history'

export type LocalHistory = { id: string; attached: boolean; refresh: () => Promise<number> }

/**
 * Brings messages written in the provider's CLI back into the Session, only when asked. Nothing is
 * offered while a provider runtime is attached: the engine refuses to read under a live client.
 */
export function useLocalHistory(source?: LocalHistory) {
  const refresh = source?.attached ? undefined : source?.refresh
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState({ message: '', error: false })
  const generation = useRef(0)
  const pending = useRef(false)

  // A check belongs to the source it started on; one left behind must not report or scan.
  useEffect(() => {
    setBusy(false)
    setResult({ message: '', error: false })
    return () => {
      generation.current++
      pending.current = false
    }
  }, [refresh])

  const check = useCallback(async () => {
    if (!refresh || pending.current) return
    const ticket = generation.current
    pending.current = true
    setBusy(true)
    setResult({ message: '', error: false })
    try {
      const added = await readHistory(() => ticket === generation.current, refresh)
      if (ticket === generation.current && added !== undefined) {
        setResult({
          message: added ? `Added ${added} new ${added === 1 ? 'message' : 'messages'}.` : 'No new messages.',
          error: false
        })
      }
    } catch (reason) {
      if (ticket === generation.current) setResult({ message: String(reason), error: true })
    } finally {
      if (ticket === generation.current) {
        pending.current = false
        setBusy(false)
      }
    }
  }, [refresh])

  if (!refresh) return
  return { busy, ...result, refresh: () => void check() }
}
