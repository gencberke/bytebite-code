import type { QueuedMessageView } from './composer-view'
export type WorkControlView = {
  messages: QueuedMessageView[]
  canSteer: boolean
  paused?: boolean
  pausedReason?: string
  /** Rises each time the queue leaves a pause, so Resume knows the queue ran (`SessionWorkControl`). */
  unpaused?: number
  active: boolean
}
