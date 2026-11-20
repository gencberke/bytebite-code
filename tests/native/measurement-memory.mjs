/**
 * GEN-62 memory: a completed Turn with a 5 MiB command output. The output is
 * opened and closed repeatedly; host and WebContent resident memory, the
 * retained history cache and DOM nodes are compared before the first opening
 * and after the last closing plus a settling time.
 */
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { until } from './codex-app.mjs'
import { withHistoryResources } from './history-resource-sampling.mjs'
import { MeasuredApp, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { composerReady } from './measurement-page.mjs'

export const OUTPUT_BYTES = 5 * 1024 * 1024
export const OPENINGS = 5
/** RSS from ps lags the allocator; these are settling times, not readiness waits. */
export const SETTLE_BEFORE_MS = 5000
export const SETTLE_AFTER_MS = 10000

const line = 'MEMORY output line for the measured five MiB command output. ' + 'x'.repeat(60) + '\n'
const output = line.repeat(Math.ceil(OUTPUT_BYTES / line.length)).slice(0, OUTPUT_BYTES)

const page = (browser) =>
  browser.execute(() => ({
    domNodes: document.querySelectorAll('*').length,
    retained: window.__SPHYRNA_HISTORY_METRICS__?.()
  }))

export async function memory({ service, binary, root, fixtures, index }) {
  const workspace = await fixtures.workspace()
  await writeFile(join(workspace, 'large-command-source.txt'), output)
  const app = new MeasuredApp({ service, binary, root, id: `memory-${index}`, scenario: 'large-output', workspace })
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'continue'), 'release\n')
  const phases = {}
  const openings = []
  await app.measure(async () => {
    const browser = app.browser
    await composerReady(browser)
    await browser.$('textarea[aria-label="Message"]').setValue('Measured 5 MiB output')
    await browser.$('button[aria-label="Send"]').click()
    await until(async () => (await app.latestStatus()) === 'completed', 'the 5 MiB Turn completes', 120000)
    await app.expandWork()
    const row = await until(async () => {
      for (const candidate of await browser.$$('[data-slot="tool-line"]'))
        if ((await candidate.getText()).includes('Read fixture.txt and write the requested file')) return candidate
    }, 'the command row')
    const disclosure = row.$(':scope > button[aria-expanded]')
    if ((await disclosure.getAttribute('aria-expanded')) === 'true') await disclosure.click()
    await withHistoryResources(app, () => sleep(SETTLE_BEFORE_MS))
    phases.before = { resources: app.result.resources, page: await page(browser) }
    await withHistoryResources(app, async () => {
      for (let opening = 0; opening < OPENINGS; opening++) {
        const started = Date.now()
        await disclosure.click()
        await until(
          () =>
            browser.execute(() => {
              const pre = document.querySelector('[data-slot="tool-line"] pre.max-h-64')
              return (pre?.textContent.length ?? 0) >= 5 * 1024 * 1024
            }),
          'the whole output shows',
          60000
        )
        const shown = Date.now()
        await disclosure.click()
        await until(async () => !(await row.$('pre.max-h-64').isExisting()), 'the output closes')
        openings.push({ openToShownMs: shown - started, closeMs: Date.now() - shown })
      }
      await sleep(SETTLE_AFTER_MS)
    })
    phases.after = { resources: app.result.resources, page: await page(browser) }
  })
  const rss = (phase, role) =>
    phase.resources.samples.at(-1).processes.find((process) => process.role === role).rssBytes
  const peak = (role) => phases.after.resources.peakRssBytes[role]
  const metrics = {
    'memory.hostBeforeBytes': rss(phases.before, 'host'),
    'memory.hostAfterBytes': rss(phases.after, 'host'),
    'memory.hostPeakBytes': peak('host'),
    'memory.hostAfterRatio': rss(phases.after, 'host') / rss(phases.before, 'host'),
    'memory.webContentBeforeBytes': rss(phases.before, 'webContent'),
    'memory.webContentAfterBytes': rss(phases.after, 'webContent'),
    'memory.webContentPeakBytes': peak('webContent'),
    'memory.webContentAfterRatio': rss(phases.after, 'webContent') / rss(phases.before, 'webContent'),
    'memory.retainedBytesBefore': phases.before.page.retained?.bytes,
    'memory.retainedBytesAfter': phases.after.page.retained?.bytes,
    'memory.domNodesBefore': phases.before.page.domNodes,
    'memory.domNodesAfter': phases.after.page.domNodes,
    'memory.openToShownMedianMs': [...openings.map((o) => o.openToShownMs)].sort((a, b) => a - b)[
      Math.floor(openings.length / 2)
    ],
    ...lockMetrics(app.aggregates)
  }
  return {
    metrics,
    raw: {
      outputBytes: OUTPUT_BYTES,
      openings,
      settleBeforeMs: SETTLE_BEFORE_MS,
      settleAfterMs: SETTLE_AFTER_MS,
      phases,
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
}
