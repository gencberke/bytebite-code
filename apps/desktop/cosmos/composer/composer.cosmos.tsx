import * as fixtures from '@/components/composer/composer.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'idleEmpty',
  'idleMultilineDraft',
  'workingStop',
  'workingQueueAndSteer',
  'workingQueueWithoutSteer',
  'stopping',
  'sendDisabled',
  'attachments',
  'planAndFullAccess',
  'runtimeModeMenuOpen',
  'modelPickerOpen',
  'effortPanelOpen',
  'frozenModelOptions',
  'contextPopoverOpen',
  'slashMenuOpen',
  'slashMenuFiltered',
  'slashMenuLoadingSkills',
  'skillPills'
])
