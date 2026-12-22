import { useEffect } from 'react'
import type { DashboardFlow, SummaryInput } from './dashboard'
import type { SessionController } from './session-controller'
import type { DashboardQuery } from '../generated/contracts'

export function useDashboardRefresh(
  controller: SessionController,
  flow: DashboardFlow,
  state: ReturnType<DashboardFlow['view']['read']>,
  selection: DashboardQuery['selection'] | undefined,
  recent: SummaryInput[],
  covered: boolean
) {
  useEffect(() => controller.watchUsageLimits(), [controller])
  useEffect(() => {
    void flow.usage()
  }, [flow])
  useEffect(() => {
    if (!selection || !state.interval || state.busy || state.storageError || covered) return
    const run = () => void flow.refresh(selection, recent, true)
    const id = window.setTimeout(run, Math.max(0, state.lastAttempt + state.interval * 60000 - Date.now()))
    document.addEventListener('visibilitychange', run)
    return () => {
      clearTimeout(id)
      document.removeEventListener('visibilitychange', run)
    }
  }, [selection, flow, recent, state.interval, state.busy, state.lastAttempt, state.storageError, covered])
}
