import * as fixtures from '@/components/session-list/session-row.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'readUnreadAndStates',
  'currentAmongSiblings',
  'childrenCollapsedAndExpanded',
  'worktree',
  'longTitleAndBranch',
  'keyboardAndPointer'
])
