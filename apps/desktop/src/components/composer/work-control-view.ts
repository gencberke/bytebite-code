import type { QueuedMessageView } from './composer-view'
export type WorkControlView = {
  messages: QueuedMessageView[]
  canSteer: boolean
  paused?: boolean
  pausedReason?: string
  active: boolean
  steer?: { text: string; status: 'submitting' | 'applied' | 'rejected' | 'uncertain'; reason?: string }
  stopVisible: boolean
}
