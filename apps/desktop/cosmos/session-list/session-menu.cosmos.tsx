import * as fixtures from '@/components/session-list/session-menu.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'rightClickForMenu',
  'renamingInPlace',
  'deleteWithWorktree',
  'removeProjectConfirm'
])
