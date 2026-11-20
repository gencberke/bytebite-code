/**
 * GEN-62 repeated Session navigation on the base generated store: alternate two
 * Sessions, then visit every Session once. Each selection is timed from the
 * click to the selected Session's history with no content still loading; the
 * history reads, the retained history cache and host/WebContent RSS are kept.
 */
import { until } from './codex-app.mjs'
import { withHistoryResources } from './history-resource-sampling.mjs'
import { MeasuredApp, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { armWatch, watched } from './measurement-page.mjs'

export const ALTERNATIONS = 10

const median = (values) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)]

const selected = (id) =>
  document.querySelector('[data-session-id]')?.getAttribute('data-session-id') === id &&
  !!document.querySelector('[data-turn-status]') &&
  !document.querySelector('[data-slot="history-content"]')

export async function navigation({ service, binary, root, fixtures, index }) {
  const store = await fixtures.store('base')
  const app = new MeasuredApp({
    service,
    binary,
    root,
    id: `navigation-${index}`,
    workspace: await fixtures.workspace()
  })
  await app.useStore(store.directory)
  const selections = []
  await app.measure(async () => {
    const ids = await until(async () => {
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
    await withHistoryResources(app, async () => {
      for (let turn = 0; turn < ALTERNATIONS; turn++) {
        await select(ids[0], 'alternate')
        await select(ids[1], 'alternate')
      }
      for (const id of ids) await select(id, 'visit')
    })
  })
  const phase = (name) => selections.filter((entry) => entry.phase === name).map((entry) => entry.ms)
  const resources = app.result.resources
  const last = resources.samples.at(-1)
  const first = resources.samples[0]
  const rss = (sample, role) => sample.processes.find((process) => process.role === role).rssBytes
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
    ...lockMetrics(app.aggregates)
  }
  return {
    metrics,
    raw: { selections, resources, slowestLockSites: slowestLockSites(app.aggregates) }
  }
}
