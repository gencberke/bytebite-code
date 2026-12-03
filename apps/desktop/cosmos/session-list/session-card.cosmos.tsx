import * as fixtures from '@/components/session-list/session-card.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'needsYou',
  'recent',
  'shortPreviewAndLongTitle',
  'keyboardAndPointer'
])
