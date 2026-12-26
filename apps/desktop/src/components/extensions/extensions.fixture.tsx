import { defineFixture } from '@/fixtures/define-fixture'
import { ExtensionsDemo } from './extensions-demo'

export const discover = defineFixture({ width: 1320, render: () => <ExtensionsDemo /> })
export const installed = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="installed" /> })
export const configuration = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="configuration" /> })
export const install = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="install" /> })
export const updates = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="updates" /> })
export const reviewUpdate = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="review" /> })
export const slashMenu = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="slash" /> })
export const narrow = defineFixture({ width: 556, render: () => <ExtensionsDemo narrow /> })
export const filtered = defineFixture({ width: 1320, render: () => <ExtensionsDemo start="filtered" /> })
export const installedNarrow = defineFixture({ width: 465, render: () => <ExtensionsDemo start="installed" narrow /> })
