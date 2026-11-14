import { defineFixture } from '@/fixtures/define-fixture'
import { RevertFlow } from './revert-flow'
import type { RevertFlowView } from './revert-flow-view'

const sample: RevertFlowView = {
  phase: 'inspect',
  turnLabel: 'Turn 2',
  removedTurns: 2,
  queuedWork: 1,
  affectedPaths: ['README.md', 'src/sidebar.tsx'],
  backupDestination: '/mock/revert-backups/session-1/turn-2',
  notice: 'Simulation only: no provider, real files, or backup are changed.'
}
const fixture = (value: Partial<RevertFlowView>) =>
  defineFixture({
    render: () => (
      <RevertFlow view={{ ...sample, ...value }} onCancel={() => {}} onConfirm={() => {}} onClose={() => {}} />
    )
  })
export const inspect = fixture({})
export const backingUp = fixture({ phase: 'backing-up' })
export const restoring = fixture({ phase: 'restoring' })
export const success = fixture({ phase: 'success' })
export const unavailable = fixture({
  phase: 'unavailable',
  reason: 'Simulated conversation rollback is unavailable for this provider.'
})
