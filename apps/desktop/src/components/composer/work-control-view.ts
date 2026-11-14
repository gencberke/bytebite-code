import type { QueuedMessageView } from './composer-view'
export type WorkControlView = {
  messages: QueuedMessageView[]
  canSteer: boolean
  pausedReason?: string
  activeLabel?: string
  nextLabel: string
  steer?: { text: string; status: 'submitting' | 'applied' | 'rejected' | 'uncertain'; reason?: string }
  stopVisible: boolean
}
