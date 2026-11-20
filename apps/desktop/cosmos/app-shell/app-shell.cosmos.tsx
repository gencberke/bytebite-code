import * as fixtures from '@/components/app-shell/app-shell.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'settledSession',
  'workingWithPendingApproval',
  'sidebarCollapsed',
  'newSession',
  'changesOpen',
  'translucentSidebar',
  'translucentSidebarAndConversation',
  'translucentLow',
  'translucentHigh'
])
