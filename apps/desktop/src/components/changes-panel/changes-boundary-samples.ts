import type { ChangesBoundaryView } from './changes-boundary-view'

export const initialBoundary: ChangesBoundaryView = {
  title: 'From the initial workspace baseline',
  detail: 'Workspace snapshots include changes made outside this conversation.'
}
export const laterBoundary: ChangesBoundaryView = {
  title: 'Tracking from before Turn 2',
  detail: 'Earlier turns are untracked. Initializing Git does not recreate their changes.'
}
export const failedCapture: ChangesBoundaryView = {
  title: 'Workspace changes were not captured',
  detail: 'The conversation is saved. Review changes to retry the checkpoint.',
  failed: true
}
