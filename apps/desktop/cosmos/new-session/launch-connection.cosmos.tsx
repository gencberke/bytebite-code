import * as fixtures from '@/components/new-session/launch-connection.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, ['unconfigured', 'checking', 'ready', 'managedDetailsOpen', 'missingCli'])
