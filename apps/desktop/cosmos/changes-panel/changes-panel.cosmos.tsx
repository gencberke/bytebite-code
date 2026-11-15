import * as fixtures from '@/components/changes-panel/changes-panel.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'allChanges',
  'oneTurnWithRevert',
  'noChanges',
  'loading',
  'loadError',
  'withoutGit'
])
