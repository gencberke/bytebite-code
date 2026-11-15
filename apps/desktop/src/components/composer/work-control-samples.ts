import type { WorkControlView } from './work-control-view'
export const pausedQueue: WorkControlView = {
  messages: [
    {
      id: 'queued-1',
      text: 'Check the result and summarize the change.',
      settingsLabel: 'GPT-6 Luna · High · Read only · Plan'
    }
  ],
  canSteer: false,
  active: false,
  pausedReason: 'Work was stopped. Accepted messages stay queued.',
  stopVisible: false
}
export const uncertainGuidance: WorkControlView = {
  ...pausedQueue,
  pausedReason: undefined,
  active: true,
  canSteer: true,
  stopVisible: true,
  steer: {
    text: 'Focus on the public API first.',
    status: 'uncertain',
    reason: 'No acknowledgement received. The queued message is retained.'
  }
}
