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
      style: { setProperty: (/** @type {string} */ name, /** @type {string} */ value) => (values[name] = value) }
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

test('transparency levels reach data-window-material on the root and clear when off', () => {
  const element = root()
  for (const level of /** @type {const} */ (['medium', 'high', 'max'])) {
    applyAppearance(element, { ...defaultAppearance, translucency: level }, false)
    assert.equal(element.dataset.windowMaterial, level)
  }
  applyAppearance(element, { ...defaultAppearance, translucency: 'off' }, false)
  assert.equal('windowMaterial' in element.dataset, false, 'Off removes the window material attribute')
})

test('the floating frame marks the root and keeps no window material behind its opaque backdrop', () => {
  const element = root()
  applyAppearance(element, { ...defaultAppearance, translucency: 'max' }, false, 'floating')
  assert.equal(element.dataset.frame, 'floating', 'menus and dialogs portaled to the body take its tokens')
  assert.equal('windowMaterial' in element.dataset, false, 'a saved level would thin the composer card')
})
