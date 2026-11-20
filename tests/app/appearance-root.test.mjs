import assert from 'node:assert/strict'
import { test } from 'node:test'
import { applyAppearance } from '../../apps/desktop/src/app/appearance-root.ts'
import { defaultAppearance } from '../../apps/desktop/src/app-source/appearance-source.ts'

// A stand-in root element with only the class list and dataset that applyAppearance touches.
/** @type {() => HTMLElement} */
const root = () => {
  const classes = new Set()
  return /** @type {HTMLElement} */ ({
    classList: {
      toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)),
      contains: (name) => classes.has(name)
    },
    dataset: {}
  })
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
