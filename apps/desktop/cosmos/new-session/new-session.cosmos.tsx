import * as fixtures from '@/components/new-session/new-session.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'gitProjectReady',
  'folderWithoutGit',
  'projectPickerOpen',
  'managedPickerOpen',
  'providerPickerOpen',
  'workspacePickerOpen',
  'baseBranchSubmenuOpen',
  'recentFoldersPicker'
])
