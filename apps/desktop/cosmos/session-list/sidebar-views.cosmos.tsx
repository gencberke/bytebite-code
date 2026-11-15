import * as fixtures from '@/components/session-list/sidebar-views.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'projectView',
  'activityByAttention',
  'activityByLastActivity',
  'projectGroupControls'
])
