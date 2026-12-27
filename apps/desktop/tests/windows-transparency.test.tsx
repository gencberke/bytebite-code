import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import type { TranslucencySetting } from '../src/components/settings/settings-sections'

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('on Windows a saved 10% or 30% shows as the level it looks like', async (t) => {
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'navigator')
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'navigator', previous)
    else Reflect.deleteProperty(globalThis, 'navigator')
  })
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { platform: 'Win32' } })
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { AppearanceSettings } = await import('../src/components/settings/appearance-settings')
  const { defaultAppearance } = await import('../src/app-source/appearance-source')
  const { appearanceSettingsValue } = await import('../src/screens/appearance-mapping')
  const shown = (translucency: TranslucencySetting) =>
    /aria-label="Transparency, ([^"]+)"/.exec(
      renderToStaticMarkup(
        createElement(
          TooltipProvider,
          null,
          createElement(AppearanceSettings, {
            value: appearanceSettingsValue({ ...defaultAppearance, translucency }),
            onValueChange() {}
          })
        )
      )
    )?.[1]
  assert.deepEqual((['off', 'min', 'low', 'mediumLow', 'medium', 'high', 'max'] as const).map(shown), [
    'Off',
    '20%',
    '20%',
    '40%',
    '40%',
    '60%',
    '80%'
  ])
})
