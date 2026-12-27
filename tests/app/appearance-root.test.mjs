import assert from 'node:assert/strict'
import { test } from 'node:test'
import { applyAppearance } from '../../apps/desktop/src/app/appearance-root.ts'
import { defaultAppearance } from '../../apps/desktop/src/app-source/appearance-source.ts'

/** @type {Map<HTMLElement, Record<string, string>>} */
const styles = new Map()
// A stand-in root element with only the class list, dataset and style that applyAppearance touches.
/** @type {() => HTMLElement} */
const root = () => {
  const classes = new Set()
  /** @type {Record<string, string>} */
  const values = {}
  const element = /** @type {HTMLElement} */ (
    /** @type {unknown} */ ({
      classList: {
        toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)),
        contains: (name) => classes.has(name)
      },
      dataset: {},
      style: {
        setProperty: (/** @type {string} */ name, /** @type {string} */ value) => (values[name] = value),
        removeProperty: (/** @type {string} */ name) => delete values[name]
      }
    })
  )
  styles.set(element, values)
  return element
}

test('the Motion setting reaches the root, where the motion variants read it', () => {
  const element = root()
  applyAppearance(element, { ...defaultAppearance, motion: 'reduced' }, false)
  assert.equal(element.dataset.motion, 'reduced')
  applyAppearance(element, { ...defaultAppearance, motion: 'full' }, false)
  assert.equal(element.dataset.motion, 'full')
  applyAppearance(element, { ...defaultAppearance, motion: 'system' }, false)
  assert.equal('motion' in element.dataset, false, 'System leaves motion to the system setting')
})

test('the font and type sizes reach the root, where every text size derives from them', () => {
  const element = root()
  applyAppearance(element, { ...defaultAppearance, font: 'geist', uiFontSize: 16, codeFontSize: 13 }, false)
  assert.equal(element.dataset.font, 'geist')
  assert.equal(styles.get(element)?.['--ui-font-size'], '16px')
  assert.equal(styles.get(element)?.['--code-font-size'], '13px')
  applyAppearance(element, defaultAppearance, false)
  assert.equal('font' in element.dataset, false, 'the system face needs no attribute')
  assert.equal(styles.get(element)?.['--ui-font-size'], '14px')
})

test('a mode uses its own colors, or the theme’s, and a faint accent never colors links or focus', () => {
  const element = root()
  const token = (/** @type {string} */ name) => styles.get(element)?.[`--theme-${name}`]
  const own = { accent: '#202028', background: '#1a1a20', text: '#f0f0f4', sidebar: null }
  /** @type {typeof defaultAppearance} */
  const value = { ...defaultAppearance, colorTheme: 'midnight', darkColors: own }
  applyAppearance(element, value, true)
  assert.equal(token('background'), own.background)
  assert.equal(token('ring'), own.text, 'focus stays visible')
  assert.equal(token('link'), undefined)
  const drawn = element.dataset.theme
  applyAppearance(element, value, false)
  assert.notEqual(token('background'), own.background, 'light keeps the theme’s colors')
  assert.equal(token('link'), token('accent'))
  assert.notEqual(element.dataset.theme, drawn, 'the scenes hear about the change')
})

test('text and states follow the tone of the surface, whatever the mode, and the sidebar has its own', () => {
  const element = root()
  const token = (/** @type {string} */ name) => styles.get(element)?.[`--theme-${name}`]
  const own = { accent: '#ff8a5c', background: '#131a2b', text: '#e8edf8', sidebar: '#efe3d2' }
  /** @type {typeof defaultAppearance} */
  const value = { ...defaultAppearance, mode: 'light', lightColors: own }
  applyAppearance(element, value, false)
  assert.equal(element.classList.contains('dark'), true, 'a dark background in light mode takes the light inks')
  assert.equal(element.dataset.mode, 'light')
  assert.equal(element.dataset.sidebarTone, 'light')
  assert.equal(token('sidebar'), own.sidebar)
  assert.notEqual(token('sidebar-text'), own.text, 'text that would not read on the sidebar gives way')
  applyAppearance(element, { ...value, lightColors: { ...own, sidebar: null } }, false)
  assert.equal(element.dataset.sidebarTone, undefined)
  assert.equal(token('sidebar'), undefined, 'without a color of its own it follows the background')
})

test('transparency levels reach data-window-material on the root and clear when off', () => {
  const element = root()
  for (const level of /** @type {const} */ (['min', 'low', 'mediumLow', 'medium', 'high', 'max'])) {
    applyAppearance(element, { ...defaultAppearance, translucency: level }, false)
    assert.equal(element.dataset.windowMaterial, level)
  }
  applyAppearance(element, { ...defaultAppearance, translucency: 'off' }, false)
  assert.equal('windowMaterial' in element.dataset, false, 'Off removes the window material attribute')
})
