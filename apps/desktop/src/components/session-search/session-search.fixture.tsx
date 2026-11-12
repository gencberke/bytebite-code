import { defineFixture } from '@/fixtures/define-fixture'
import { SessionSearchPaletteDemo, SessionSearchPanelDemo } from './session-search-demo'

export const recent = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo /> })

export const sessionsAndMessages = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo initialQuery="reader" /> })

export const sessionsOnly = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo initialQuery="idempotency" /> })

export const noMatches = defineFixture({ width: 576, render: () => <SessionSearchPanelDemo initialQuery="kubernetes" /> })

export const palette = defineFixture({ width: 576, render: () => <SessionSearchPaletteDemo /> })
