import type { RevertOperation } from '@/app-source/revert-source'
import type { RevertFlowView } from '@/components/changes-panel/revert-flow-view'

export function revertView(operation: RevertOperation): RevertFlowView {
  return {
    phase: operation.phase,
    turnLabel: `Turn ${operation.position + 1}`,
    affectedPaths: operation.affectedPaths,
    removedTurns: operation.laterTurnCount + 1,
    queuedWork: operation.queuedWorkCount,
    backupDestination: operation.mockBackupDestination,
    notice: operation.notice,
    reason: operation.reason
  }
}
