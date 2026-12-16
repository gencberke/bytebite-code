/**
 * GEN-62 repeated Session navigation on a generated store (base unless named): alternate two
 * Sessions, then visit every Session once. Each selection is timed from the
 * click to the selected Session's history with no content still loading; the
 * history reads, the retained history cache and host/WebContent RSS are kept,
 * and RSS is then watched for up to a minute for its return within 10% of the start.
 */
import { revealSessions, until } from './codex-app.mjs'
import { applyMeasuredAppearance } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { measureRendererPhase } from './measurement-renderer-phase.mjs'
import { MeasuredApp, lockMetrics, rssReturn, rssReturnMetrics, slowestLockSites } from './measurement-app.mjs'
import { armWatch, watched } from './measurement-page.mjs'

export const ALTERNATIONS = 10

const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]

const rss = (sample, role) => sample.processes.find((process) => process.role === role).rssBytes

const selected = (id) =>
  document.querySelector('[data-session-id]')?.getAttribute('data-session-id') === id &&
  !!document.querySelector('[data-turn-status]') &&
  !document.querySelector('[data-slot="history-content"]')

export async function navigation({ service, binary, root, fixtures, index }, storeName = 'base') {
  const store = await fixtures.store(storeName)
  const workspace = await fixtures.workspace()
  const app = new MeasuredApp({
    service,
    binary,
    root,
    id: `navigation-${index}`,
    workspace
  })
  await app.useStore(store.directory)
  const selections = []
  const sampler = process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY ? await macCounters(workspace) : undefined
  let measured
  let appearance
  let navigationResources
  let back
  await app.measure(async () => {
    if (sampler) appearance = await applyMeasuredAppearance(app)
    const ids = await until(async () => {
      await revealSessions(app.browser)
      const rows = await app.browser.$$('[data-session-row-id]').map((row) => row.getAttribute('data-session-row-id'))
      return rows.length >= store.summary.sessions ? rows : false
    }, 'every generated Session listed')
    const select = async (id, phase) => {
      const name = `navigation-${selections.length}`
      await armWatch(app.browser, name, selected, [id])
      const readsBefore = (await app.browser.execute(() => window.__measure.reads.length)) ?? 0
      await app.browser.$(`[data-session-row-id="${id}"] [role="button"]`).click()
      const watch = await watched(app.browser, name)
      const reads = await app.browser.execute((from) => window.__measure.reads.slice(from), readsBefore)
      const click = await app.browser.execute(() => window.__measure.clicks.at(-1))
      selections.push({ id, phase, clickAt: click.at, shownAt: watch.shownAt, ms: watch.shownAt - click.at, reads })
    }
    measured = await measureRendererPhase(app, sampler, async () => {
      for (let turn = 0; turn < ALTERNATIONS; turn++) {
        await select(ids[0], 'alternate')
        await select(ids[1], 'alternate')
      }
      for (const id of ids) await select(id, 'visit')
    })
    const start = app.result.resources.samples[0]
    navigationResources = app.result.resources
    const before = Object.fromEntries(['host', 'webContent'].map((role) => [role, rss(start, role)]))
    back = await rssReturn(app, before)
  })
  const phase = (name) => selections.filter((entry) => entry.phase === name).map((entry) => entry.ms)
  const resources = navigationResources
  const last = resources.samples.at(-1)
  const first = resources.samples[0]
  const metrics = {
    'navigation.alternateMedianMs': median(phase('alternate')),
    'navigation.alternateMaxMs': Math.max(...phase('alternate')),
    'navigation.visitMedianMs': median(phase('visit')),
    'navigation.visitMaxMs': Math.max(...phase('visit')),
    'navigation.readsPerSelection':
      selections.reduce((total, entry) => total + entry.reads.length, 0) / selections.length,
    'navigation.retainedBytesAfter': last.cache?.bytes,
    'navigation.retainedEntriesAfter': last.cache?.entries,
    'navigation.hostRssStartBytes': rss(first, 'host'),
    'navigation.hostRssEndBytes': rss(last, 'host'),
    'navigation.webContentRssStartBytes': rss(first, 'webContent'),
    'navigation.webContentRssEndBytes': rss(last, 'webContent'),
    ...rssReturnMetrics('navigation', back),
    ...lockMetrics(app.aggregates)
  }
  for (const [name, value] of Object.entries(measured))
    if (Number.isFinite(value)) metrics[`navigation.${name}`] = value
  return {
    metrics,
    raw: { appearance, selections, resources, rssReturn: back, slowestLockSites: slowestLockSites(app.aggregates) }
  }
}
