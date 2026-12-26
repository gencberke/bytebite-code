import { useCallback, useEffect, useRef, useState } from 'react'
import { readHistory } from '@/lib/external-history'

export type LocalHistory = { id: string; attached: boolean; refresh: () => Promise<number> }

// The inspector pane is keyed by Session. Keep a preference on this device
// only, and never schedule scans for closed Sessions or on a polling timer.
export function useLocalHistory(source?: LocalHistory) {
  const id = source?.id
  const refresh = source?.attached ? undefined : source?.refresh
  const key = id && 'bytebite.localHistory.' + id
  const [enabled, setEnabled] = useState(false)
  const [loadedKey, setLoadedKey] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState({ message: '', error: false })
  const generation = useRef(0)
  const pending = useRef(false)
  const queued = useRef(false)
  const returnDue = useRef(true)

  useEffect(() => {
    try {
      setEnabled(!!key && window.localStorage.getItem(key) === '1')
    } catch {
      setEnabled(false)
    }
    setLoadedKey(key)
  }, [key])

  useEffect(() => {
    setBusy(false)
    setResult({ message: '', error: false })
    return () => {
      generation.current++
      pending.current = false
      queued.current = false
    }
  }, [key, refresh])

  const check = useCallback(async () => {
    if (!refresh || pending.current) return
    const ticket = generation.current
    pending.current = true
    queued.current = true
    setBusy(true)
    setResult({ message: '', error: false })
    try {
      const added = await readHistory(
        () => ticket === generation.current,
        () => {
          queued.current = false
          return refresh()
        }
      )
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

  // The pane is keyed by Session: one check belongs to this mount when its
  // preference loads. Availability changes under the same mount do not scan.
  useEffect(() => {
    if (loadedKey !== key || !returnDue.current) return
    returnDue.current = false
    if (enabled) void check()
  }, [check, enabled, key, loadedKey])

  useEffect(() => {
    if (!enabled || loadedKey !== key || !refresh) return
    const onReturn = () => {
      void check()
    }
    window.addEventListener('focus', onReturn)
    return () => window.removeEventListener('focus', onReturn)
  }, [check, enabled, key, loadedKey, refresh])

  if (!key) return
  return {
    enabled,
    busy,
    attached: source?.attached,
    ...result,
    refresh: () => void check(),
    toggle(value: boolean) {
      try {
        if (value) window.localStorage.setItem(key, '1')
        else window.localStorage.removeItem(key)
        if (!value && queued.current) {
          generation.current++
          queued.current = false
          pending.current = false
          setBusy(false)
        }
        setEnabled(value)
        if (value && !enabled && loadedKey === key && refresh) void check()
      } catch {
        setResult({ message: 'Could not save this preference. Check manually instead.', error: true })
      }
    }
  }
}
