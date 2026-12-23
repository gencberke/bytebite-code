import { sessions } from './session-list-samples'
import type { SessionPreviewView } from './session-preview-view'

export const backpressurePreview: SessionPreviewView = {
  id: 'backpressure',
  defaultOpen: true,
  state: sessions.backpressure.state,
  model: 'GPT-5.4',
  lastActivityAtMs: 0,
  read: async () => ({
    prompt: 'Check that the terminal stays responsive while a command writes a long burst of output.',
    reply: sessions.backpressure.preview
  })
}

export const previewClock = { now: () => 9 * 60_000, subscribe: () => () => {} }
