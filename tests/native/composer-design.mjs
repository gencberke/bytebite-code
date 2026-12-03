import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'

/** Drive the controls in their new positions, then compare the two live surfaces with the approved previews. */
export async function composerDesign(app, { shot, viewport }) {
  const { browser } = app
  await app.setup()
  const project = join(app.control, 'ledger-api')
  await mkdir(project, { recursive: true })
  await app.seedProject(project)
  await app.chooseProject('ledger-api')

  // The sidebar toggle stays beside the traffic lights; the view toggle sits beside the app's name
  // at the top of the sidebar and holds its place while Activity view is not connected.
  const viewToggle = browser.$('aside button[aria-label="Activity view"]')
  assert.equal(await viewToggle.getAttribute('aria-disabled'), 'true')
  assert.ok(await browser.$('header button[aria-label="Hide sidebar"]').isDisplayed())

  const launch = browser.$('[data-slot="new-session"]')
  // The headline names the place (GEN-290); this folder has no Git, so no branch follows it.
  assert.equal(await launch.$('h1').getText(), 'What should we work on in ledger-api?')
  assert.ok(await launch.$('p=Welcome back').isDisplayed())
  const composer = browser.$('[data-slot="composer"]')
  // The harness is picked in the model picker's rail; the chip under the bar names it (GEN-192).
  assert.equal(await composer.$('button[aria-label="Provider"]').isExisting(), false)
  const model = composer.$('button[aria-label="Model and options, Codex"]')
  await model.click()
  await browser.$('[role="slider"][aria-label="Effort"]').waitForDisplayed()
  await browser.$('[role="group"][aria-label="Harness"] button[aria-pressed="true"]').waitForDisplayed()
  await composer.$('textarea').click()
  await browser.$('[role="slider"][aria-label="Effort"]').waitForExist({ reverse: true })
  assert.equal(await launch.$('[data-slot="headline-project"]').getText(), 'ledger-api')
  assert.equal(await composer.$('[data-slot="composer-checkout"]').isExisting(), false)
  await shot(app, 'design-launch', { keepFocus: true })
  // The approved launch preview fixes its canvas at 960 × 640. Resize the native
  // window around its actual chrome to compare both panels at that same size.
  const chrome = await browser.execute(() => {
    const canvas = document.querySelector('[data-slot="new-session"]').getBoundingClientRect()
    return { width: innerWidth - canvas.width, height: innerHeight - canvas.height }
  })
  await viewport(browser, 960 + chrome.width, 640 + chrome.height)
  const canvasSize = await launch.getSize()
  assert.deepEqual([canvasSize.width, canvasSize.height], [960, 640])
  await shot(app, 'design-launch-reference-size', { keepFocus: true })
  await viewport(browser, 1280, 850)
  for (const palette of ['warm', 'cool']) {
    await browser.execute((palette) => (document.documentElement.dataset.palette = palette), palette)
    await shot(app, `design-launch-${palette}`, { keepFocus: true })
  }
  await browser.execute(() => delete document.documentElement.dataset.palette)

  await viewport(browser, 800, 700)
  await controlsFit(browser)
  await shot(app, 'design-launch-narrow', { keepFocus: true })
  await viewport(browser, 1280, 850)

  await app.send('Check the composer in this project')
  await app.partial()
  assert.ok(await composer.$('button[aria-label="Stop the agent"]').isDisplayed())
  assert.equal(await composer.$('textarea').getAttribute('placeholder'), 'Queue a message')
  await shot(app, 'design-working')
  await viewport(browser, 800, 700)
  await browser.$('button[aria-label="Show side panel"]').click()
  await browser.$('button[aria-label="Hide side panel"]').waitForDisplayed()
  await controlsFit(browser)
  // Beside the side panel the labels no longer fit: the chips keep one row, as icons.
  const row = await browser.execute(() => {
    const element = document.querySelector('[data-slot="composer-controls"]')
    const textarea = document.querySelector('[data-slot="composer"] textarea')
    return {
      compact: element.dataset.compact,
      height: element.getBoundingClientRect().height,
      draftHeight: textarea.getBoundingClientRect().height
    }
  })
  assert.equal(row.compact, 'true', 'the run controls drop to their icons')
  assert.ok(row.height <= 41, `the run controls keep one row: ${row.height}px`)
  assert.ok(row.draftHeight <= 41, `the empty draft keeps one line: ${row.draftHeight}px`)
  await composer.$('textarea').click()
  await shot(app, 'design-working-narrow-panel')
  await composer.$('button[aria-label="Stop the agent"]').click()
  await browser.$('[data-turn-status="stopping"]').waitForExist()
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted', { expand: false })
  await composer.$('button[aria-label="Send"]').waitForDisplayed()
  app.result.assertions.push(
    'An actual Project was selected, the provider and model menus opened, the controls fit an 800px window even with the side panel open, dropping to one row of icons with a one-line draft, the window bar over the sidebar held its toggle and the unconnected Activity view toggle, and the round Send and Stop buttons started and interrupted the Turn.'
  )
}

async function controlsFit(browser) {
  // The chips drop to their icons once the composer has measured the new width.
  await browser
    .waitUntil(
      () =>
        browser.execute(() => document.querySelector('[data-slot="composer-controls"]')?.dataset.compact === 'true'),
      {
        timeout: 3000
      }
    )
    .catch(() => undefined)
  const narrow = await browser.execute(() => {
    const composer = document.querySelector('[data-slot="composer"]')
    const content = composer.closest('main').getBoundingClientRect()
    const box = composer.getBoundingClientRect()
    return {
      width: innerWidth,
      insidePanel: box.left >= content.left - 1 && box.right <= content.right + 1,
      controls: [...composer.querySelectorAll('button, textarea')].map((button) => {
        const rect = button.getBoundingClientRect()
        return {
          name: button.getAttribute('aria-label') || button.textContent,
          inside: rect.width > 0 && rect.left >= box.left - 1 && rect.right <= Math.min(box.right, innerWidth) + 1
        }
      })
    }
  })
  assert.equal(narrow.width, 800)
  assert.ok(narrow.insidePanel, 'the composer stays in the conversation pane')
  for (const control of narrow.controls) assert.ok(control.inside, `narrow control fits: ${control.name}`)
}
