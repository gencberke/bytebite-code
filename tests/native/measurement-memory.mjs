import assert from 'node:assert/strict'
/**
 * GEN-62 memory: a completed Turn with a 5 MiB command output. The output is
 * opened and closed repeatedly; host and WebContent resident memory, the
 * retained history cache and DOM nodes are compared before the first opening
 * and after the last closing, where RSS is watched for up to a minute for the
 * time it returns within 10% of before.
 */
import { createHash } from 'node:crypto'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { until } from './codex-app.mjs'
import { withHistoryResources } from './history-resource-sampling.mjs'
import { MeasuredApp, lockMetrics, rssReturn, rssReturnMetrics, slowestLockSites } from './measurement-app.mjs'
import { applyMeasuredAppearance } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { armWatch, composerReady, watched } from './measurement-page.mjs'

export const OUTPUT_BYTES = 5 * 1024 * 1024
export const OPENINGS = 5
/** RSS from ps lags the allocator; these are settling times, not readiness waits. */
export const SETTLE_BEFORE_MS = 5000
export const RETURN_WINDOW_MS = 60000

const line = 'MEMORY output line for the measured five MiB command output. ' + 'x'.repeat(60) + '\n'
const output = line.repeat(Math.ceil(OUTPUT_BYTES / line.length)).slice(0, OUTPUT_BYTES)

const rss = (phase, role) => phase.resources.samples.at(-1).processes.find((process) => process.role === role).rssBytes

const page = (browser) =>
  browser.execute(() => ({
    domNodes: document.querySelectorAll('*').length,
    retained: window.__BYTEBITE_CODE_HISTORY_METRICS__?.()
  }))

function outputReady(expectedLength, expectedTail, requireLayout = false) {
  const pre = document.querySelector('[data-slot="tool-line"] pre.max-h-64')
  if (!pre) return false
  // Reading the PRE's textContent would join all segments into a second full body.
  const walker = document.createTreeWalker(pre, NodeFilter.SHOW_TEXT)
  const tailStart = expectedLength - expectedTail.length
  let length = 0
  let tail = ''
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const end = length + node.length
    if (end > expectedLength) return false
    if (end > tailStart) tail += node.substringData(Math.max(0, tailStart - length), end - Math.max(length, tailStart))
    length = end
  }
  return (
    length === expectedLength &&
    tail === expectedTail &&
    (!requireLayout ||
      (pre.firstElementChild?.getBoundingClientRect().width > 0 && pre.scrollHeight > pre.clientHeight))
  )
}

function numberedGeometry({ font, compareNatural = false, checkEnd = false }) {
  const pre = document.querySelector('pre.max-h-64')
  if (font) pre.style.fontSize = font
  const geometry = () => [pre.scrollWidth, pre.scrollHeight]
  const actual = geometry()
  const blocks = Array.from(pre.children)
  const columnWidthPx = blocks[0].getBoundingClientRect().width
  let natural
  if (compareNatural) {
    const saved = blocks.map((block) => block.style.contentVisibility)
    for (const block of blocks) block.style.contentVisibility = 'visible'
    natural = geometry()
    blocks.forEach((block, index) => (block.style.contentVisibility = saved[index]))
  }
  const first = blocks[0].firstChild
  const selection = window.getSelection()
  selection.setBaseAndExtent(first, first.length - 10, blocks[1].firstChild, 10)
  const selected = selection.toString()
  selection.removeAllRanges()
  let atEnd
  let selectedTail
  if (checkEnd) {
    const previousTop = pre.scrollTop
    pre.scrollTop = pre.scrollHeight
    atEnd = Math.abs(pre.scrollHeight - pre.clientHeight - pre.scrollTop) <= 1
    const range = document.createRange()
    range.selectNodeContents(blocks.at(-1))
    selectedTail = range.toString().slice(-80)
    pre.scrollTop = previousTop
  }
  const style = getComputedStyle(pre)
  return {
    actual,
    natural,
    offset: first.length,
    selected,
    atEnd,
    selectedTail,
    columnWidthPx,
    codeFontSize: style.fontSize,
    inlineFontSize: pre.style.fontSize,
    letterSpacing: style.letterSpacing,
    face: document.documentElement.dataset.font ?? 'system',
    viewportWidthPx: window.innerWidth
  }
}

async function chooseFontThroughSettings(browser, face) {
  await browser.$('button[aria-label="Settings"]').click()
  const close = browser.$('button[aria-label="Close settings"]')
  try {
    await browser.$('[data-slot="settings-page"]').waitForDisplayed()
    await browser.$('aside[aria-label="Settings pages"]').$('button=Appearance').click()
    const option = browser.$('[aria-label="Font"]').$(`button=${face === 'geist' ? 'Geist' : 'System'}`)
    await option.scrollIntoView()
    await option.click()
    await until(
      async () =>
        (await option.getAttribute('data-state')) === 'on' &&
        (await browser.$('[data-slot="settings-save-status"]').getAttribute('data-save-status')) === 'saved',
      `${face} font saved`
    )
  } finally {
    if (await close.isExisting()) {
      await close.click()
      await close.waitForExist({ reverse: true })
    }
  }
  assert.equal(await browser.execute(() => document.documentElement.dataset.font ?? 'system'), face)
}

export async function memory({ service, binary, root, fixtures, index }, numbered = false) {
  const source = numbered
    ? Array.from(
        { length: Math.ceil(OUTPUT_BYTES / line.length) },
        (_, i) => String(i).padStart(8, '0') + line.slice(8)
      )
        .join('')
        .slice(0, OUTPUT_BYTES)
    : output
  const expectedTail = source.slice(-line.length)
  const workspace = await fixtures.workspace()
  await writeFile(join(workspace, 'large-command-source.txt'), source)
  const app = new MeasuredApp({ service, binary, root, id: `memory-${index}`, scenario: 'large-output', workspace })
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'continue'), 'release\n')
  const sampleCounters = process.platform === 'darwin' ? await macCounters(workspace) : undefined
  const footprint = async () => {
    if (!sampleCounters) return undefined
    const ids = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(ids.valid && ids.host !== ids.webContent)
    const { webContent } = await sampleCounters(ids)
    assert.ok(webContent?.footprintBytes > 0, 'WebContent physical footprint available')
    return webContent.footprintBytes
  }
  let appearance
  let numberedLayout
  const phases = {}
  const openings = []
  await app.measure(async () => {
    const browser = app.browser
    if (process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY) appearance = await applyMeasuredAppearance(app)
    await composerReady(browser)
    await browser.$('textarea[aria-label="Message"]').setValue('Measured 5 MiB output')
    await browser.$('button[aria-label="Send"]').click()
    await until(async () => (await app.latestStatus()) === 'completed', 'the 5 MiB Turn completes', 120000)
    await app.expandWork()
    const row = await until(async () => {
      for (const candidate of await browser.$$('[data-slot="tool-line"]'))
        if ((await candidate.getText()).includes('scripts/read-fixture.sh')) return candidate
    }, 'the command row')
    const disclosure = row.$(':scope > button[aria-expanded]')
    if ((await disclosure.getAttribute('aria-expanded')) === 'true') await disclosure.click()
    await withHistoryResources(app, () => sleep(SETTLE_BEFORE_MS), sampleCounters)
    phases.before = { resources: app.result.resources, page: await page(browser), footprintBytes: await footprint() }
    await withHistoryResources(
      app,
      async (_app, sampleOpenState) => {
        for (let opening = 0; opening < OPENINGS; opening++) {
          const started = Date.now()
          await disclosure.click()
          await until(() => browser.execute(outputReady, source.length, expectedTail), 'the whole output shows', 60000)
          const shown = Date.now()
          await sampleOpenState(`output-open-${opening + 1}`)
          let geometry
          if (numbered) {
            geometry = await browser.execute(() => {
              const pre = document.querySelector('pre.max-h-64')
              const measure = () => ({ height: pre.scrollHeight, width: pre.scrollWidth })
              const visible = measure()
              const tail = pre.lastElementChild
              pre.scrollTop = pre.scrollHeight
              const atEnd = Math.abs(pre.scrollHeight - pre.clientHeight - pre.scrollTop) <= 1
              const range = document.createRange()
              range.selectNodeContents(tail)
              const selectedTail = range.toString().slice(-80)
              return { ...visible, atEnd, selectedTail }
            })
            assert.ok(
              geometry.atEnd && geometry.selectedTail === source.slice(-80),
              'End and the exact selectable tail'
            )
            if (opening)
              assert.deepEqual(geometry, openings[0].geometry, 'same scroll range and content after reopening')
          }
          const closing = Date.now()
          await disclosure.click()
          await until(
            () => browser.execute(() => !document.querySelector('[data-slot="tool-line"] pre.max-h-64')),
            'the output closes'
          )
          openings.push({ openToShownMs: shown - started, closeMs: Date.now() - closing, geometry })
        }
      },
      sampleCounters
    )
    phases.cycles = { resources: app.result.resources }
    const before = Object.fromEntries(['host', 'webContent'].map((role) => [role, rss(phases.before, role)]))
    phases.return = await rssReturn(app, before, { windowMs: RETURN_WINDOW_MS })
    phases.after = { page: await page(browser), footprintBytes: await footprint() }
    // Eager layout, native selection and full clipboard encoding have their own allocations.
    // Verify them after the memory-return window so they cannot inflate its readout.
    if (numbered) {
      await disclosure.click()
      await row.$('pre.max-h-64 span:last-child').waitForExist()
      const size = await browser.getWindowSize()
      const original = await browser.execute(numberedGeometry, {})
      const assertSelection = (result) =>
        assert.equal(
          result.selected,
          source.slice(result.offset - 10, result.offset + 10),
          'native cross-block selection'
        )
      const closeOutput = async () => {
        await disclosure.click()
        await row.$('pre.max-h-64').waitForExist({ reverse: true })
      }
      const measureOpening = async (name) => {
        await armWatch(browser, name, outputReady, [source.length, expectedTail, true])
        await disclosure.click()
        const watch = await watched(browser, name, 60000)
        const click = await browser.execute(() => window.__measure.clicks.at(-1))
        assert.ok(
          click && watch.armedAt <= click.at && click.at <= watch.shownAt,
          'the disclosure click precedes layout'
        )
        const geometry = await browser.execute(numberedGeometry, { checkEnd: true })
        assert.ok(geometry.atEnd && geometry.selectedTail === source.slice(-80), 'End and the exact selectable tail')
        assertSelection(geometry)
        assert.equal(geometry.codeFontSize, original.codeFontSize, 'same code size as the original opening')
        return { clickAt: click.at, layoutAt: watch.shownAt, clickToLayoutMs: watch.shownAt - click.at, geometry }
      }
      try {
        for (const [width, font] of [
          [size.width, null],
          [size.width, '14px'],
          [850, '14px']
        ]) {
          if (width !== size.width) await browser.setWindowSize(width, size.height)
          const result = await browser.execute(numberedGeometry, { font, compareNatural: true })
          assert.deepEqual(result.actual, result.natural, 'exact native geometry at each width and font size')
          assertSelection(result)
        }
        await browser.execute((fontSize) => {
          document.querySelector('pre.max-h-64').style.fontSize = fontSize
        }, original.inlineFontSize)
        await closeOutput()

        const requestedWidth = Math.max(800, Math.min(850, size.width - 80))
        assert.ok(requestedWidth < size.width, 'start wider than the native 800 px window minimum')
        await browser.setWindowSize(requestedWidth, size.height)
        const narrowSize = await browser.getWindowSize()
        await until(
          () => browser.execute((originalWidth) => window.innerWidth < originalWidth, original.viewportWidthPx),
          'the native viewport narrows before opening the log'
        )
        const firstOpen = await measureOpening('numbered-narrow-first-open')
        await closeOutput()
        const firstReopen = await measureOpening('numbered-narrow-first-reopen')
        await closeOutput()
        const secondReopen = await measureOpening('numbered-narrow-second-reopen')
        const narrowOpenings = [firstOpen, firstReopen, secondReopen]
        const narrow = narrowOpenings[0].geometry
        assert.ok(narrow.columnWidthPx < original.columnWidthPx, 'the measured log column is narrower')
        for (const { geometry } of narrowOpenings.slice(1)) {
          assert.equal(geometry.columnWidthPx, narrow.columnWidthPx, 'reopens use the same narrower column')
          assert.deepEqual(geometry.actual, narrow.actual, 'reopens keep the same native scroll range')
        }

        const alternateFace = original.face === 'geist' ? 'system' : 'geist'
        let changedFace
        try {
          await chooseFontThroughSettings(browser, alternateFace)
          changedFace = await browser.execute(numberedGeometry, { compareNatural: true, checkEnd: true })
          assert.equal(changedFace.face, alternateFace)
          assert.equal(changedFace.codeFontSize, original.codeFontSize, 'changing face keeps the same code size')
          assert.equal(changedFace.columnWidthPx, narrow.columnWidthPx, 'the font check uses the same narrow column')
          assert.deepEqual(
            changedFace.actual,
            changedFace.natural,
            'exact native geometry after changing the Settings face'
          )
          assert.ok(
            changedFace.atEnd && changedFace.selectedTail === source.slice(-80),
            'End still reaches the exact tail'
          )
          assertSelection(changedFace)
        } finally {
          if ((await browser.execute(() => document.documentElement.dataset.font ?? 'system')) !== original.face)
            await chooseFontThroughSettings(browser, original.face)
        }
        numberedLayout = {
          original,
          originalWindowWidthPx: size.width,
          requestedNarrowWindowWidthPx: requestedWidth,
          narrowWindowWidthPx: narrowSize.width,
          narrowOpenings,
          changedFace
        }
      } finally {
        await browser.setWindowSize(size.width, size.height)
      }
      const copied = await browser.executeAsync((done) => {
        Object.defineProperty(navigator.clipboard, 'writeText', {
          configurable: true,
          value: async (text) => {
            delete navigator.clipboard.writeText
            const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))
            done(Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join(''))
          }
        })
        document.querySelector('button[aria-label="Copy output"]').click()
      })
      assert.equal(copied, createHash('sha256').update(source).digest('hex'), 'exact full Copy value')
      await closeOutput()
    }
  })
  const peak = (role) => phases.cycles.resources.peakRssBytes[role]
  const back = phases.return
  const reopens = openings
    .slice(1)
    .map((opening) => opening.openToShownMs)
    .sort((a, b) => a - b)
  const metrics = {
    'memory.hostBeforeBytes': back.host.before,
    'memory.hostAfterBytes': back.host.last,
    'memory.hostPeakBytes': peak('host'),
    'memory.webContentBeforeFootprintBytes': phases.before.footprintBytes,
    'memory.webContentAfterFootprintBytes': phases.after.footprintBytes,
    'memory.webContentBeforeBytes': back.webContent.before,
    'memory.webContentAfterBytes': back.webContent.last,
    'memory.webContentPeakBytes': peak('webContent'),
    // LastRatio is the last sample of the window over before; ReturnMs is
    // present only when the process came back within 10% inside it.
    ...rssReturnMetrics('memory', back),
    'memory.retainedBytesBefore': phases.before.page.retained?.bytes,
    'memory.retainedBytesAfter': phases.after.page.retained?.bytes,
    'memory.domNodesBefore': phases.before.page.domNodes,
    'memory.domNodesAfter': phases.after.page.domNodes,
    'memory.firstOpenMs': openings[0].openToShownMs,
    'memory.reopenMedianMs': (reopens[1] + reopens[2]) / 2,
    ...(numberedLayout && {
      'memory.firstReopenMs': openings[1].openToShownMs,
      'memory.narrowFirstOpenLayoutMs': numberedLayout.narrowOpenings[0].clickToLayoutMs,
      'memory.narrowFirstReopenLayoutMs': numberedLayout.narrowOpenings[1].clickToLayoutMs,
      'memory.narrowSecondReopenLayoutMs': numberedLayout.narrowOpenings[2].clickToLayoutMs,
      'memory.originalColumnWidthPx': numberedLayout.original.columnWidthPx,
      'memory.narrowColumnWidthPx': numberedLayout.narrowOpenings[0].geometry.columnWidthPx
    }),
    'memory.openToShownMedianMs': [...openings.map((o) => o.openToShownMs)].sort((a, b) => a - b)[
      Math.floor(openings.length / 2)
    ],
    ...lockMetrics(app.aggregates)
  }
  return {
    metrics,
    raw: {
      appearance,
      outputBytes: OUTPUT_BYTES,
      readiness: 'text-node length and bounded tail',
      openings,
      numberedLayout,
      settleBeforeMs: SETTLE_BEFORE_MS,
      returnWindowMs: RETURN_WINDOW_MS,
      returnOutcome: { host: back.host.outcome, webContent: back.webContent.outcome },
      phases,
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
}
