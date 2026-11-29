import { defineFixture } from '@/fixtures/define-fixture'
import { CloseWindowDialog } from './close-window-dialog'

// Pending owner review (GEN-76).
export const confirmation = defineFixture({
  render: () => <CloseWindowDialog open onCancel={() => {}} onConfirm={() => {}} />
})
