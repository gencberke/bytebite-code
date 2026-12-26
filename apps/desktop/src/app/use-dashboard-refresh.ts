import { useCallback, useRef, useEffect, useEffectEvent, useLayoutEffect, useState } from 'react'
import { dashboardFocused, revision, type DashboardFlow, type SummaryInput } from './dashboard'
import type { SessionController } from './session-controller'
import type { DashboardQuery } from '../generated/contracts'

export function useDashboardRefresh(
  controller: SessionController,
  flow: DashboardFlow,
  state: ReturnType<DashboardFlow['view']['read']>,
  selection: DashboardQuery['selection'] | undefined,
  recent: SummaryInput[],
  covered: boolean,
  onSelect?: (id: string) => void
) {
  useEffect(() => {
    void flow.usage(false)
  }, [flow])
  const [focused, setFocused] = useState(dashboardFocused)
  const usageWatched = focused && !covered
  // Limits refresh only while Dashboard is foreground and uncovered.
  useEffect(() => (usageWatched ? controller.watchUsageLimits() : undefined), [controller, usageWatched])
  useLayoutEffect(() => {
    const sync = () => {
      const active = dashboardFocused()
      setFocused(active)
      if (!active) flow.cancelAutomatic()
    }
    const blur = () => {
      setFocused(false)
      flow.cancelAutomatic()
    }
    sync()
    document.addEventListener('visibilitychange', sync)
    window.addEventListener('focus', sync)
    window.addEventListener('blur', blur)
    return () => {
      document.removeEventListener('visibilitychange', sync)
      window.removeEventListener('focus', sync)
      window.removeEventListener('blur', blur)
      flow.cancelAutomatic()
    }
  }, [flow])
  useLayoutEffect(() => {
    if (covered) flow.cancelAutomatic()
  }, [covered, flow])

  const enabled = !!selection && !!state.interval && !state.busy && !state.storageError && !covered && focused
  const changed = enabled && recent.some((p) => state.attempted?.[p.projectId] !== revision(p))
  const run = useEffectEvent(() => {
    if (changed && selection) void flow.refresh(selection, recent, true)
  })
  useLayoutEffect(() => {
    if (!changed) return
    const id = window.setTimeout(() => run(), Math.max(0, state.lastAttempt + state.interval * 60000 - Date.now()))
    return () => window.clearTimeout(id)
  }, [changed, flow, state.interval, state.lastAttempt])

  const latest = useRef({ onSelect, flow, selection, recent })
  useLayoutEffect(() => {
    latest.current = { onSelect, flow, selection, recent }
  })
  const open = useCallback((id: string) => latest.current.onSelect?.(id), [])
  const refresh = useCallback(() => {
    const { flow, selection, recent } = latest.current
    if (selection) void flow.refresh(selection, recent)
  }, [])
  return { open, refresh }
}
