import type { KeepAwakeView } from '@/components/status-bar/status-bar-view'
import type { KeepAwakeStatus } from '@/generated/contracts'

/** The host's status as the cup and its menu show it (GEN-44, variant A for a refusal). */
export function keepAwakeView(status: KeepAwakeStatus): KeepAwakeView {
  return {
    mode: status.mode,
    active: status.state === 'held',
    failure: status.state === 'failed' ? (status.reason ?? 'The system could not prevent sleep.') : undefined
  }
}
