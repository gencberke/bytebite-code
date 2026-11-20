import * as fixtures from '@/components/session-timeline/plans-and-notices.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'taskListInRunningTurn',
  'dockedTaskList',
  'planCard',
  'notices',
  'providerProcessFailure',
  'keptWhenFolded',
  'autoContinueCountdown'
])
