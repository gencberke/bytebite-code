import * as fixtures from '@/components/session-requests/approval-card.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'fileEdit',
  'commandWithReasonAndAccess',
  'mcpConnector',
  'sendingAnswer',
  'narrow'
])
