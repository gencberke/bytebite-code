import { chooseSetting } from './steps/settings-steps.mjs'
import assert from 'node:assert/strict'
import { hostWindow } from './window-visibility.mjs'

/** Count actual GPU draw submissions from the draft canvas over identical sampling windows. */
export async function draftCoveredMotion(app) {
  const { browser } = app
  const settings = () => browser.$('button[aria-label="Settings"]')
  const close = () => browser.$('button[aria-label="Close settings"]')
  await settings().waitForDisplayed()
  await settings().click()
  await browser.$('aside[aria-label="Settings pages"]').$('button=Appearance').click()
  await chooseSetting(browser, 'Motion', 'Full')
  await close().click()
  await hostWindow(app.control, 'restore')
  const canvas = browser.$('canvas[data-slot="scene-backdrop"]')
  await canvas.waitForDisplayed()
  const sample = () =>
    browser.executeAsync((done) => {
      const gl = document.querySelector('canvas[data-slot="scene-backdrop"]')?.getContext('webgl2')
      if (!gl) return done({ draws: 0, focused: document.hasFocus(), context: false })
      const draw = gl.drawArrays
      let draws = 0
      gl.drawArrays = function (...args) {
        draws++
        return draw.apply(this, args)
      }
      setTimeout(() => {
        gl.drawArrays = draw
        done({ draws, focused: document.hasFocus(), context: !gl.isContextLost() })
      }, 2000)
    })
  const before = await sample()
  await settings().click()
  await browser.$('[data-slot="settings-page"]').waitForDisplayed()
  const covered = await sample()
  await close().click()
  const after = await sample()
  app.result.draftDrawsInTwoSeconds = { before, covered, after }
  for (const phase of [before, covered, after]) assert.ok(phase.focused && phase.context, JSON.stringify(phase))
  assert.ok(before.draws > 0 && after.draws > 0, 'the uncovered draft animates before and after Settings')
  assert.equal(covered.draws, 0, 'the covered draft submits no WebGL draws')
  app.result.assertions.push(
    'Settings pauses the draft canvas while retaining the surface and resumes motion on close.'
  )
}
