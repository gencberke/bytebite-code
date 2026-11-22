import * as fixtures from '@/components/session-timeline/tool-run.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'foldedRuns',
  'openRunWithFailure',
  'unconfirmedOutcome',
  'openLinesWithOutput',
  'externalToolsRunning',
  'externalToolsSettled',
  'classifiedRun',
  'openReasoning'
])
