import { defineFixture } from '@/fixtures/define-fixture'
import { ProjectAdoptionDialog } from './project-adoption-dialog'
import { conflictingMove, movingSession, unavailableMove } from './project-adoption-samples'
const actions = { onClose() {}, onPreview() {}, onResolve() {}, onConfirm() {} }
// Pending owner review; existing dialog fixtures remain unchanged.
export const conflicts = defineFixture({ render: () => <ProjectAdoptionDialog view={conflictingMove} {...actions} /> })
export const moving = defineFixture({ render: () => <ProjectAdoptionDialog view={movingSession} {...actions} /> })
export const unsupported = defineFixture({
  render: () => <ProjectAdoptionDialog view={unavailableMove} {...actions} />
})
