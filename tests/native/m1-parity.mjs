import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { browserFiles, imageBase64 } from './attachments.mjs'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'
import { bringToFront } from './window-visibility.mjs'

// GEN-29 release parity: the composer, working-composer and Edited-line states changed after
// 0.1.11, captured in the app for comparison with their fixtures. Geometry is recorded, not judged.

const message = (app) => app.browser.$('textarea[aria-label="Message"]')

function geometry(app) {
  return app.browser.execute(() => {
    const box = (element) => {
      if (!element) return null
      const r = element.getBoundingClientRect()
      return { x: r.x, y: r.y, width: r.width, height: r.height, centerY: r.y + r.height / 2 }
    }
    const composer = document.querySelector('[data-slot="composer"]')
    const textarea = composer?.querySelector('textarea[aria-label="Message"]')
    const style = textarea && getComputedStyle(textarea)
    const attach = composer?.querySelector('button[aria-label="Attach file"]')
    const send = composer?.querySelector('button[aria-label="Send"], button[aria-label="Stop the agent"]')
    const lineHeight = style && parseFloat(style.lineHeight)
    const padding = style ? parseFloat(style.paddingTop) + parseFloat(style.paddingBottom) : 0
    return {
      fontSize: style?.fontSize,
      lineHeight: style?.lineHeight,
      // WebKit draws the caret at the line box height of the textarea's font.
      caretHeightPx: lineHeight,
      textarea: box(textarea),
      lines: textarea && lineHeight ? Math.round((textarea.scrollHeight - padding) / lineHeight) : null,
      horizontalOverflow: textarea ? textarea.scrollWidth > textarea.clientWidth + 1 : null,
      attach: box(attach),
      send: box(send),
      firstLineCenterY:
        textarea && lineHeight
          ? textarea.getBoundingClientRect().y + parseFloat(style.paddingTop) + lineHeight / 2
          : null,
      thumbnails: [...(composer?.querySelectorAll('ul[aria-label="Attachments"] img') ?? [])].map((img) => ({
        alt: img.alt,
        loaded: img.complete && img.naturalWidth > 0,
        naturalWidth: img.naturalWidth,
        box: box(img)
      })),
      attachmentList: box(composer?.querySelector('ul[aria-label="Attachments"]'))
    }
  })
}

/** Waits for decoded thumbnails; a tile that never decodes is recorded and the capture still runs. */
async function waitForThumbnails(app, count, observed) {
  try {
    await until(async () => {
      const g = await geometry(app)
      return g.thumbnails.length === count && g.thumbnails.every((t) => t.loaded)
    }, `${count} draft image thumbnails decoded`)
  } catch (error) {
    observed.thumbnailFailures ??= []
    observed.thumbnailFailures.push({ error: String(error), thumbnails: (await geometry(app)).thumbnails })
  }
}

/** Run after the fixture pairs are written, so a failed expectation still leaves its pictures. */
export function assertComposerStates({ thumbnailFailures, interruptRequests, draftAfterStop }) {
  assert.equal(thumbnailFailures, undefined, 'draft image thumbnails decode')
  assert.equal(interruptRequests, 1, 'a double click on Stop sends one interrupt')
  assert.equal(draftAfterStop, 'Run the slow tests too', 'the draft stays through Stop')
}

export async function m1ComposerStates(app, { shot }) {
  const { browser } = app
  const observed = {}
  await app.setup()
  await message(app).waitForDisplayed()
  observed.idle = await geometry(app)
  await shot(app, 'm1-composer-idle')

  // Working composer: Stop acknowledges a double click once and the draft stays (GEN-285).
  await app.send('Check the composer for the release')
  await app.partial()
  await message(app).setValue('Run the slow tests too')
  const before = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/interrupt')
  await browser.execute(() => {
    const stop = document.querySelector('[data-slot="composer"] button[aria-label="Stop the agent"]')
    stop.click()
    stop.click()
  })
  observed.stopRequested = await browser.execute(() => {
    const composer = document.querySelector('[data-slot="composer"]')
    const button = composer.querySelector('button[aria-label="Stop the agent"], button[aria-label^="Stopping"]')
    return {
      label: button?.getAttribute('aria-label'),
      disabled: button?.disabled ?? null,
      spinner: !!composer.querySelector('[aria-label="Stopping"], [data-slot="pending-icon"], [role="status"]'),
      draft: composer.querySelector('textarea').value,
      text: composer.textContent
    }
  })
  await browser.$('[data-turn-status="stopping"]').waitForExist()
  await shot(app, 'm1-stop-requested', { keepFocus: true })
  const interrupts = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/interrupt')
  observed.interruptRequests = interrupts.length - before.length
  await app.gate('interrupt-terminal')
  await app.terminal('interrupted', { expand: false })
  await browser.$('[data-slot="composer"] button[aria-label="Send"]').waitForDisplayed()
  observed.draftAfterStop = await message(app).getValue()

  // Plain draft: one line, then a wrapped paragraph at the default text size.
  await message(app).setValue('Summarize the release notes')
  observed.oneLine = await geometry(app)
  await message(app).setValue(
    'Read the decisions log and the roadmap, then list every open question that still blocks the release, ' +
      'naming the owner of each one and the document where it was raised, and keep the list short enough ' +
      'to read in one glance before the meeting starts tomorrow morning.'
  )
  observed.wrapped = await geometry(app)

  // Image draft: two real image files go through the app's own preparation and come back as thumbnails.
  const hero = await readFile(new URL('../../apps/desktop/src/assets/brand/hero.png', import.meta.url))
  await message(app).setValue('What changed between these two screenshots?')
  assert.equal(
    await browserFiles(app, 'paste', [
      { name: 'before.png', type: 'image/png', base64: hero.toString('base64') },
      { name: 'after.png', type: 'image/png', base64: imageBase64 }
    ]),
    true
  )
  await waitForThumbnails(app, 2, observed)
  observed.imageDraft = await geometry(app)
  await shot(app, 'm1-image-draft')

  // Mixed draft: a text file beside the two images.
  await message(app).setValue('Compare the decisions with both screenshots.')
  await browserFiles(app, 'paste', [
    {
      name: 'decisions.md',
      type: 'text/markdown',
      base64: Buffer.from('# Decisions\n\nShip 0.1.12.\n').toString('base64')
    }
  ])
  await until(
    () =>
      browser.execute(
        () => !!document.querySelector('ul[aria-label="Attachments"] button[aria-label="Inspect decisions.md"]')
      ),
    'file chip shown'
  )
  await waitForThumbnails(app, 2, observed)
  observed.mixedDraft = await geometry(app)
  await shot(app, 'm1-mixed-draft')
  await writeFile(join(app.output, 'observations.json'), JSON.stringify(observed, null, 2))
  app.result.observations = observed
}

/** A completed Turn's Edited line, focused by keyboard so its tooltip opens, then activated. */
export async function m1EditedTooltip(app, { shot }) {
  const { browser, workspace } = app
  await writeFile(join(workspace, 'updated.txt'), '-- count\nkeep\nfiller 3\nfiller 4\nold last\n')
  await writeFile(join(workspace, 'deleted.txt'), '+++ old content\n')
  commitWorkspaceBaseline(workspace)
  await app.setup()
  await app.send('Create, edit and delete the disposable workspace files')
  await app.approval()
  await app.choose('Allow once')
  await app.gate('resolution')
  await app.terminal('completed', { expand: false })
  const line = browser.$('[data-slot="turn-changes-line"]')
  await line.waitForDisplayed()
  const scroll = () => browser.execute(() => document.querySelector('[data-slot="history-scroll"]')?.scrollTop)
  await bringToFront(app)
  await browser.execute(() => document.querySelector('[data-slot="turn-changes-line"]').focus({ preventScroll: true }))
  const tooltip = browser.$('[data-slot="tooltip-content"]')
  await tooltip.waitForDisplayed({ timeout: 5000 })
  const observed = {
    summary: await line.getText(),
    accessibleName: await line.getAttribute('aria-label'),
    tooltip: await tooltip.getText()
  }
  await shot(app, 'm1-edited-tooltip', { keepFocus: true })
  const top = await scroll()
  // The embedded driver's Enter is a synthetic KeyboardEvent, which never activates a native
  // button; keyboard activation needs a person. Press the focused line where it is instead.
  observed.keyboardActivation = 'not driven: synthetic Enter cannot activate a native button'
  await browser.execute(() => document.activeElement.click())
  const panel = browser.$('[data-slot="changes-panel"]')
  await panel.waitForDisplayed()
  observed.scrollBefore = top
  observed.scrollAfter = await scroll()
  observed.summaryAfter = await line.getText()
  await writeFile(join(app.output, 'observations.json'), JSON.stringify(observed, null, 2))
  app.result.observations = observed
  assert.match(observed.tooltip, /current workspace changes/i)
  assert.equal(observed.summaryAfter, observed.summary)
}
