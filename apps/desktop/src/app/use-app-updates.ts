import { useCallback, useEffect, useRef, useState } from 'react'
import type { AppUpdateSource, ReleaseChannel } from '@/app-source/app-updates'

type Result = {
  phase: 'idle' | 'checking' | 'available' | 'current' | 'failed' | 'installing'
  latest?: string
  notes?: string
  error?: string
  saveError?: boolean
}

export function useAppUpdates(source?: AppUpdateSource) {
  const [channel, setChannel] = useState<ReleaseChannel>(source?.channel ?? 'stable')
  const [result, setResult] = useState<Result>({ phase: 'idle' })
  const [upgraded, setUpgraded] = useState(false)
  useEffect(() => {
    if (source?.automatic && source.recordUpgrade()) setUpgraded(true)
  }, [source])
  const busy = useRef(false)
  const check = useCallback(
    async (value: ReleaseChannel) => {
      if (!source || busy.current) return
      busy.current = true
      setResult({ phase: 'checking' })
      try {
        const latest = await source.check(value)
        setResult(latest ? { phase: 'available', latest: latest.version, notes: latest.notes } : { phase: 'current' })
      } catch (error) {
        setResult({ phase: 'failed', error: String(error) })
      } finally {
        busy.current = false
      }
    },
    [source]
  )

  useEffect(() => {
    if (!source?.automatic) return
    const launch = setTimeout(() => void check(channel), 0)
    const timer = setInterval(() => void check(channel), 6 * 60 * 60 * 1000)
    return () => {
      clearTimeout(launch)
      clearInterval(timer)
    }
  }, [source, channel, check])

  if (!source) return
  return {
    ...result,
    channel,
    version: source.version,
    history: source.history,
    upgraded,
    dismissUpgrade: () => setUpgraded(false),
    refresh: () => void check(channel),
    select: (next: ReleaseChannel) => {
      if (busy.current || next === channel) return
      try {
        source.save(next)
        setChannel(next)
        if (!source.automatic) void check(next)
        else setResult({ phase: 'idle' })
      } catch {
        setResult({ ...result, saveError: true })
      }
    },
    install: async () => {
      if (busy.current || !result.latest) return
      busy.current = true
      setResult({ phase: 'installing' })
      try {
        // A fresh Beta install may next receive a stable binary. Keep its subscription.
        source.save(channel)
        await source.install(channel, result.latest)
      } catch (error) {
        busy.current = false
        setResult({ phase: 'failed', error: String(error) })
      }
    }
  }
}
