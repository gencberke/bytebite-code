import assert from 'node:assert/strict'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

const themes = ['light', 'dark']

async function capture(browser, output, name, label, draft) {
  const frames = {}
  for (const theme of themes) {
    await browser.execute((dark) => {
      document.documentElement.classList.toggle('dark', dark)
      document.documentElement.dataset.motion = 'reduced'
    }, theme === 'dark')
    await browser.executeAsync((done) => {
      document.body.getBoundingClientRect()
      const animations = document
        .getAnimations()
        .filter((animation) => animation.effect?.getTiming().iterations !== Infinity)
      if (document.hidden) {
        for (const animation of animations) {
          try {
            animation.finish()
          } catch {
            /* Detached animation. */
          }
        }
        done()
      } else {
        Promise.all(animations.map((animation) => animation.finished.catch(() => {}))).then(() =>
          requestAnimationFrame(() => requestAnimationFrame(done))
        )
      }
    })
    const attributes = await browser.execute(() => {
      const send = document.querySelector('button[aria-busy="true"]')
      const spinner = send?.querySelector('[data-slot="pending-icon"]')
      const message = document.querySelector('textarea[aria-label="Message"]')
      if (!send || !spinner || !message) return null
      const button = getComputedStyle(send)
      const icon = getComputedStyle(spinner)
      return {
        label: send.getAttribute('aria-label'),
        disabled: send.disabled,
        editable: !message.readOnly,
        draft: message.value,
        size: [button.width, button.height],
        radius: button.borderRadius,
        background: button.backgroundColor,
        opacity: button.opacity,
        spinner: [icon.width, icon.height, icon.color, icon.animationName],
        viewport: [window.innerWidth, window.innerHeight]
      }
    })
    assert.ok(attributes, `visible wait control in ${name} / ${theme}`)
    assert.equal(attributes.label, label)
    assert.equal(attributes.draft, draft)
    assert.equal(attributes.disabled, true)
    assert.equal(attributes.editable, true)
    const screenshot = join(output, `${name}-${theme}.png`)
    await browser.saveScreenshot(screenshot)
    frames[theme] = { screenshot, attributes }
  }
  return frames
}

export async function captureComposerWait(browser, output, label, draft) {
  const appearance = await browser.execute(() => ({
    dark: document.documentElement.classList.contains('dark'),
    motion: document.documentElement.dataset.motion ?? null
  }))
  try {
    return await capture(browser, output, 'app-wait', label, draft)
  } finally {
    await browser.execute(({ dark, motion }) => {
      document.documentElement.classList.toggle('dark', dark)
      if (motion === null) delete document.documentElement.dataset.motion
      else document.documentElement.dataset.motion = motion
    }, appearance)
  }
}

export async function compareComposerWait(browser, output, state, label, draft, app) {
  const origin = await browser.getUrl()
  try {
    const fixture = new URL('/fixtures.html', origin)
    fixture.search = new URLSearchParams({ file: 'components/composer/composer', state, bare: '1', motion: 'reduced' })
    await browser.url(fixture.href)
    await until(
      () =>
        browser.execute(
          (state) =>
            new URLSearchParams(location.search).get('state') === state &&
            Boolean(document.querySelector('[data-fixture-root] button[aria-busy="true"]')),
          state
        ),
      `${state} fixture loaded`
    )
    const reference = await capture(browser, output, 'fixture-wait', label, draft)
    await writeFile(join(output, 'wait-pair.json'), JSON.stringify({ app, reference }, null, 2))
    for (const theme of themes) {
      assert.deepEqual(app[theme].attributes, reference[theme].attributes, `${state} wait control in ${theme}`)
    }
  } finally {
    await browser.url(origin)
    await browser.$('[data-engine-ready="true"]').waitForExist()
  }
}
