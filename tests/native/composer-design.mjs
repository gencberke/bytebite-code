import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'

/** Drive the controls in their new positions, then compare the two live surfaces with the approved previews. */
export async function composerDesign(app, { shot, viewport }) {
  const { browser } = app
  await app.setup()
  // A Git Project on main, so the headline names both the place and the branch (GEN-290).
  const project = join(app.control, 'ledger-api')
  await mkdir(project, { recursive: true })
  await writeFile(join(project, 'README.md'), '# ledger-api\n')
  const git = (...args) =>
    execFileSync(
      'git',
      ['-c', 'commit.gpgsign=false', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', ...args],
      {
        cwd: project,
        env: { ...process.env, GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1' },
        stdio: 'ignore'
      }
    )
  git('init', '-q', '--initial-branch=main')
  git('add', '-A')
  git('commit', '-qm', 'fixture')
  await app.seedProject(project)
  await app.chooseProject('ledger-api')

  // The sidebar toggle stays beside the traffic lights; the view toggle sits beside the app's name
  // at the top of the sidebar and starts in Projects view.
  const viewToggle = browser.$('aside button[aria-label="Activity view"]')
  assert.equal(await viewToggle.getAttribute('aria-pressed'), 'false')
  assert.ok(await browser.$('header button[aria-label="Hide sidebar"]').isDisplayed())

  const launch = browser.$('[data-slot="new-session"]')
  // The headline names the place and its branch, each opening its picker.
  await until(
    async () => (await launch.$('h1').getText()) === 'What should we work on in ledger-api on main?',
    'the headline names the Project and its branch'
  )
  assert.equal(await launch.$('[data-slot="headline-workspace"]').getText(), 'main')
  assert.ok(await launch.$('p=Welcome back').isDisplayed())
  const composer = browser.$('[data-slot="composer"]')
  // The harness is picked in the model picker's rail; the model chip in the card's foot names it (GEN-192).
  assert.equal(await composer.$('button[aria-label="Provider"]').isExisting(), false)
  const model = composer.$('button[aria-label="Model and options, Codex"]')
  await model.click()
  // The scripted model offers one effort and no options, so the picker opens on the model list.
  await browser.$('input[placeholder="Search models"]').waitForDisplayed()
  assert.equal(await browser.$('[role="slider"][aria-label="Effort"]').isExisting(), false)
  await browser.$('[role="group"][aria-label="Harness"] button[aria-pressed="true"]').waitForDisplayed()
  await composer.$('textarea').click()
  await browser.$('input[placeholder="Search models"]').waitForExist({ reverse: true })
  assert.equal(await launch.$('[data-slot="headline-project"]').getText(), 'ledger-api')
  assert.equal(await composer.$('[data-slot="composer-checkout"]').isExisting(), false)
  await shot(app, 'design-launch', { keepFocus: true })
  // The headline fixture fixes its canvas at 800 × 600. Resize the native window
  // around its actual chrome to compare both panels at that same size.
  const chrome = await browser.execute(() => {
    const canvas = document.querySelector('[data-slot="new-session"]').getBoundingClientRect()
    return { width: innerWidth - canvas.width, height: innerHeight - canvas.height }
  })
  await viewport(browser, 800 + chrome.width, 600 + chrome.height)
  const canvasSize = await launch.getSize()
  assert.deepEqual([canvasSize.width, canvasSize.height], [800, 600])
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
  // Beside the side panel the labels no longer fit: keep one row with a readable model name.
  const row = await browser.execute(() => {
    const element = document.querySelector('[data-slot="composer-controls"]')
    const textarea = document.querySelector('[data-slot="composer"] textarea')
    const style = getComputedStyle(textarea)
    return {
      compact: element.dataset.compact,
      model: element.querySelector('[data-model-picker] span[id] > span')?.getBoundingClientRect().width,
      height: element.getBoundingClientRect().height,
      draftHeight: textarea.getBoundingClientRect().height,
      twoLines: parseFloat(style.paddingTop) + parseFloat(style.paddingBottom) + 2 * parseFloat(style.lineHeight)
    }
  })
  assert.equal(row.compact, 'true', 'the run controls use compact spacing')
  assert.ok(row.model > 1, 'the model name remains visible beside the side panel')
  assert.ok(row.height <= 41, `the run controls keep one row: ${row.height}px`)
  assert.ok(
    Math.abs(row.draftHeight - row.twoLines) <= 1,
    `the empty draft keeps two lines' room: ${row.draftHeight}px of ${row.twoLines}px`
  )
  await composer.$('textarea').click()
  await shot(app, 'design-working-narrow-panel')
  await composer.$('button[aria-label="Stop the agent"]').click()
  await browser.$('[data-turn-status="stopping"]').waitForExist()
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted', { expand: false })
  await composer.$('button[aria-label="Send"]').waitForDisplayed()
  app.result.assertions.push(
    'An actual Git Project was selected and the headline named it and its branch, the model menu opened on its harness rail, the card fit an 800px window even with the side panel open, its foot dropping to one row of icons over an empty draft with two lines of room, the window bar over the sidebar held its toggle and the Activity view toggle in Projects view, and the round Send and Stop buttons started and interrupted the Turn.'
  )
}

async function controlsFit(browser) {
  // The chips compact once the composer has measured the new width.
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
