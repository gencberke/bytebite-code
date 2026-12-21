import { defineFixture } from '@/fixtures/define-fixture'
import { ShortcutOverview } from './shortcut-overview'

export const overview = defineFixture({ width: 720, render: () => <ShortcutOverview onClose={() => undefined} /> })
