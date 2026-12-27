import { useLayoutEffect, useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { applyColors, colorTheme } from '@/lib/color-theme'
import { AppearanceSettings } from './appearance-settings'
import { appearanceSample, appSettingsPages } from './application-settings-samples'
import { SettingsPage } from './settings-page'
import type { AppearanceSettingsValue } from './settings-sections'

/** The page over the root it changes, which is given back when the fixture leaves. */
function Page(saved: Partial<AppearanceSettingsValue>) {
  const [value, setValue] = useState({ ...appearanceSample, ...saved })
  useLayoutEffect(() => {
    const root = document.documentElement
    const before = [...root.attributes].map(({ name, value }) => [name, value] as const)
    const mode = root.classList.contains('dark') ? 'dark' : 'light'
    applyColors(root, value[`${mode}Colors`] ?? colorTheme(value.palette)[mode], value.contrast, mode)
    root.dataset.font = value.font
    root.dataset.conversationFont = value.conversationFont
    root.dataset.codeFont = value.codeFont
    root.style.setProperty('--ui-font-size', `${value.uiFontSize}px`)
    root.style.setProperty('--conversation-font-size', `${value.conversationFontSize}px`)
    root.style.setProperty('--code-font-size', `${value.codeFontSize}px`)
    return () => {
      for (const { name } of [...root.attributes]) root.removeAttribute(name)
      for (const [name, value] of before) root.setAttribute(name, value)
    }
  }, [value])
  return (
    <div className="h-410 overflow-hidden rounded-xl bg-panel">
      <SettingsPage
        pageId="appearance"
        pages={appSettingsPages}
        onPageChange={() => undefined}
        onClose={() => undefined}
      >
        <AppearanceSettings value={value} onValueChange={setValue} />
      </SettingsPage>
    </div>
  )
}

const page = (saved: Partial<AppearanceSettingsValue>, width = 1100) =>
  defineFixture({ width, render: () => <Page {...saved} /> })

export const graphite = page({ palette: 'graphite' })
export const midnight = page({ palette: 'midnight' })
/** A denser sidebar beside a larger, serif conversation. */
export const textByArea = page({
  palette: 'ember',
  uiFontSize: 12,
  conversationFont: 'serif',
  conversationFontSize: 17,
  codeFont: 'classic',
  codeFontSize: 14
})
/** A dark background in light mode, with an accent that hardly shows. */
const faint = { ...colorTheme('midnight').dark, text: colorTheme('orchid').light.accent }
/** Text too close to its background says so. */
export const custom = page({ palette: 'midnight', lightColors: faint, darkColors: faint })
/** A dark sidebar beside a light conversation, or the other way round: its text and states follow it. */
export const ownSidebar = page({
  palette: 'warm',
  lightColors: { ...colorTheme('warm').light, sidebar: colorTheme('orchid').dark.background },
  darkColors: { ...colorTheme('warm').dark, sidebar: colorTheme('warm').light.background }
})
export const narrow = page({}, 620)
