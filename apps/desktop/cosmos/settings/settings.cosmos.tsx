import * as fixtures from '@/components/settings/settings.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'general',
  'appearance',
  'sessionView',
  'notifications',
  'providers',
  'providersChecking'
])
