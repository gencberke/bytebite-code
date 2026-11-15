import * as fixtures from '@/components/session-timeline/file-change.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'fileChangesFolded',
  'fileChangeOpenWithGap',
  'turnChanges',
  'turnChangesWithoutGit'
])
