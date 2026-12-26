import { defineFixture } from '@/fixtures/define-fixture'
import { ExtensionsDemo } from './extensions-demo'

export const library = defineFixture({ width: 1280, render: () => <ExtensionsDemo /> })
export const byProject = defineFixture({ width: 1280, render: () => <ExtensionsDemo start="project" /> })
export const updates = defineFixture({ width: 1280, render: () => <ExtensionsDemo start="updates" /> })
export const reviewUpdate = defineFixture({ width: 1280, render: () => <ExtensionsDemo start="review" /> })
export const slashMenu = defineFixture({ width: 1280, render: () => <ExtensionsDemo start="slash" /> })
export const narrow = defineFixture({ width: 680, render: () => <ExtensionsDemo start="project" narrow /> })
