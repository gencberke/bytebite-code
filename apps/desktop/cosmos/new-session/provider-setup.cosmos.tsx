import * as fixtures from '@/components/new-session/provider-setup.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, ['unconfigured', 'checking', 'ready', 'missingCli'])
