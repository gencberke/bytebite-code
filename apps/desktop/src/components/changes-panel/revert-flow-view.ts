export type RevertFlowView = {
  phase: 'inspect' | 'backing-up' | 'restoring' | 'success' | 'unavailable'
  turnLabel: string
  affectedPaths: string[]
  removedTurns: number
  queuedWork: number
  backupDestination: string
  notice: string
  reason?: string
}
