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
  pausedReason: 'Work was stopped. Accepted messages stay queued.',
  nextLabel: 'GPT-6 Luna · Medium · Workspace write',
  stopVisible: false
}
export const uncertainGuidance: WorkControlView = {
  ...pausedQueue,
  pausedReason: undefined,
  activeLabel: 'GPT-6 Luna · Medium · Workspace write',
  canSteer: true,
  stopVisible: true,
  steer: {
    text: 'Focus on the public API first.',
    status: 'uncertain',
    reason: 'No acknowledgement received. The queued message is retained.'
  }
}
