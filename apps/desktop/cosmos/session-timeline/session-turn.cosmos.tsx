import * as fixtures from '@/components/session-timeline/session-turn.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'settledFolded',
  'settledUnfolded',
  'working',
  'failed',
  'lineStates',
  'lineNarrow',
  'detailEverythingOpen',
  'detailReasoningHidden'
])
