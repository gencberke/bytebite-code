import { defineFixture } from '@/fixtures/define-fixture'
import { SharedExtensionsDemo } from './shared-extensions-demo'

export const discover = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo /> })
export const search = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="search" /> })
export const add = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="add" /> })
export const addFromLink = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="link" /> })
export const addResult = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="result" /> })
export const installed = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="installed" /> })
export const detail = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="detail" /> })
export const askAgent = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="draft" /> })
export const agentProposal = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="proposal" /> })
export const agentAdded = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="added" /> })
export const agentChange = defineFixture({ width: 1320, render: () => <SharedExtensionsDemo start="change" /> })
export const narrow = defineFixture({ width: 556, render: () => <SharedExtensionsDemo narrow /> })
export const detailNarrow = defineFixture({ width: 465, render: () => <SharedExtensionsDemo start="detail" narrow /> })
