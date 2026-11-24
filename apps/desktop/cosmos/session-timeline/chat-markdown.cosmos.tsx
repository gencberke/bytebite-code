import * as fixtures from '@/components/session-timeline/chat-markdown.fixture'
import { galleryFixtures } from '../gallery-fixtures'

export default galleryFixtures(fixtures, [
  'proseCodeAndTable',
  'table',
  'wideTable',
  'tableInList',
  'inlineCodeAndLinks',
  'fileLinks'
])
