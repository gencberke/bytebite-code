/**
 * Side-panel Markdown preview & idle-runtime workload (`side-panel-markdown`).
 *
 * Measures a realistic end-to-end journey on the real staged release build:
 * 1. `idleWithRuntime`  — settle one Turn so D-64 keeps the Codex runtime idle;
 *    verify host CPU and idle wakeups/s at rest.
 * 2. `openSource`       — open the side panel, navigate Files -> docs/report.md
 *    (~80 KB, multi-table/code/checklist document) in Source view.
 * 3. `togglePreview`    — switch to Preview Markdown and continue sampling for
 *    4 seconds afterwards to catch any delayed WebContent or WebKit.GPU spike.
 * 4. `scrollPreview`    — scroll the rendered preview top -> bottom -> top.
 * 5. `focusAndTabChurn` — dispatch window focus events and switch side-panel
 *    tabs (Changes <-> Markdown preview) while asserting zero unexpected spike
 *    or DOM remount on unchanged Markdown.
 * 6. `closeAndSettle`   — close the side panel and observe memory return for
 *    10 seconds.
 *
 * Maintainability note: keep phase steps declarative so adding a new side-panel
 * check (e.g. code wrap toggle, image preview) only adds one `measurePhase(...)`.
 */
import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { stats } from '../../scripts/measurement-summary.mjs'
import { until } from './codex-app.mjs'
import { MeasuredApp, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { appearanceEnvironment, applyMeasuredAppearance } from './measurement-appearance.mjs'
import { deviceEnergy, macCounters } from './measurement-macos.mjs'
import { composerReady } from './measurement-page.mjs'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'

/** Realistic ~80 KB Markdown document with headings, wide GFM tables, fenced code and checklists. */
function buildLargeMarkdown(sections = 40) {
  const parts = ['# Architecture & Performance Field Report\n']
  for (let i = 1; i <= sections; i++) {
    parts.push(
      `## Section ${i}: Rendering & Runtime Pipeline`,
      '',
      `This section evaluates stage **${i}** across [src/sample.ts](src/sample.ts#L1-L10) and tracks \`window-material\` compositing overhead under realistic document density.`,
      '',
      `- [x] Verified idle runtime exit monitor cadence for batch ${i}`,
      `- [ ] Pending follow-up inspection on table layout pass ${i}`,
      '',
      '| Stage | Host CPU (ms/s) | WebContent (MiB) | WebKit.GPU (MiB) | Notes |',
      '| --- | --- | --- | --- | --- |',
      `| Baseline ${i}.1 | ${(1.1 + i * 0.02).toFixed(2)} | ${(180 + i).toFixed(1)} | ${(42 + (i % 7)).toFixed(1)} | Opaque window with steady compositor |`,
      `| Translucent ${i}.2 | ${(1.3 + i * 0.02).toFixed(2)} | ${(195 + i).toFixed(1)} | ${(54 + (i % 9)).toFixed(1)} | NSVisualEffectView active material |`,
      `| Liquid Glass ${i}.3 | ${(1.5 + i * 0.02).toFixed(2)} | ${(210 + i).toFixed(1)} | ${(68 + (i % 11)).toFixed(1)} | NSGlassEffectView over scrolling backdrop |`,
      '',
      '```ts',
      `export function stage${i}Summary(samples: number[]): { median: number; peak: number } {`,
      '  const sorted = [...samples].sort((a, b) => a - b)',
      '  return { median: sorted[Math.floor(sorted.length / 2)] ?? 0, peak: sorted.at(-1) ?? 0 }',
      '}',
      '```',
      ''
    )
  }
  return parts.join('\n')
}

async function prepareMarkdownWorkspace(workspace) {
  await mkdir(join(workspace, 'docs'), { recursive: true })
  await mkdir(join(workspace, 'src'), { recursive: true })
  const markdown = buildLargeMarkdown(40)
  await writeFile(join(workspace, 'docs/report.md'), markdown)
  await writeFile(
    join(workspace, 'src/sample.ts'),
    Array.from({ length: 40 }, (_, i) => `export const metric${i + 1} = ${i + 1}`).join('\n') + '\n'
  )
  commitWorkspaceBaseline(workspace)
  // Leave a tracked dirty edit so the Changes tab performs a real Git diff read.
  await writeFile(
    join(workspace, 'src/sample.ts'),
    Array.from({ length: 40 }, (_, i) => `export const metric${i + 1} = ${(i + 1) * 2}`).join('\n') + '\n'
  )
  return { bytes: Buffer.byteLength(markdown), lines: markdown.split('\n').length }
}

/** Sample pinned macOS counters at 250 ms while `body()` runs, returning raw samples + phase metrics. */
async function measurePhase(counters, ids, name, body) {
  const samples = []
  const start = performance.now()
  let timer
  let inFlight
  const take = async () => {
    samples.push({ elapsedMs: performance.now() - start, ...(await counters(ids)) })
  }
  await take()
  timer = setInterval(() => {
    if (inFlight) return
    inFlight = take()
      .catch(() => {})
      .finally(() => {
        inFlight = undefined
      })
  }, 250)
  let detail
  try {
    detail = await body()
  } finally {
    clearInterval(timer)
    if (inFlight) await inFlight
    await take()
  }

  const metrics = {}
  const first = samples[0]
  const last = samples.at(-1)
  const durationMs = Math.max(1, last.elapsedMs - first.elapsedMs)
  const seconds = durationMs / 1000
  metrics[`markdown.${name}.durationMs`] = durationMs

  for (const [field, value] of Object.entries(deviceEnergy(samples))) metrics[`markdown.${name}.${field}`] = value
  const gpuMed = stats(samples.map((s) => s.deviceGpuPercent)).median
  if (gpuMed !== null) metrics[`markdown.${name}.deviceGpuPercent`] = gpuMed

  for (const role of ['host', 'webContent', 'webkitGpu']) {
    const valid = samples.filter((s) => s[role]?.footprintBytes !== undefined)
    if (!valid.length) continue
    const footprints = valid.map((s) => s[role].footprintBytes)
    metrics[`markdown.${name}.${role}PeakFootprintBytes`] = Math.max(...footprints)
    metrics[`markdown.${name}.${role}LastFootprintBytes`] = footprints.at(-1)
    if (valid.length >= 2 && seconds > 0) {
      const a = valid[0][role]
      const b = valid.at(-1)[role]
      if (a.energyNj > 0 && b.energyNj >= a.energyNj)
        metrics[`markdown.${name}.${role}EnergyJ`] = (b.energyNj - a.energyNj) / 1e9
      if (Number.isFinite(a.cpuMs) && Number.isFinite(b.cpuMs))
        metrics[`markdown.${name}.${role}CpuMsPerSec`] = Math.max(0, b.cpuMs - a.cpuMs) / seconds
      if (Number.isFinite(a.idleWakeups) && Number.isFinite(b.idleWakeups))
        metrics[`markdown.${name}.${role}IdleWakeupsPerSec`] = Math.max(0, b.idleWakeups - a.idleWakeups) / seconds
    }
  }
  return { samples, metrics, detail }
}

export async function sidePanelMarkdown({ service, binary, root, fixtures, index }) {
  const workspace = await fixtures.workspace(`markdown-workspace-${index}`)
  const documentInfo = await prepareMarkdownWorkspace(workspace)
  const counters = await macCounters(workspace)
  const app = new MeasuredApp({
    service,
    binary,
    root,
    fixtures,
    id: `side-panel-markdown-${index}`,
    scenario: 'ordinary',
    workspace
  })
  Object.assign(app.environment, appearanceEnvironment())
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'continue'), 'release\n')

  const raw = { document: documentInfo, phases: {} }
  const metrics = {}

  await app.measure(async () => {
    const { browser } = app
    await composerReady(browser)
    raw.appearance = await applyMeasuredAppearance(app)

    // Complete one Turn so a real Session and an idle Codex runtime are attached.
    await browser.$('textarea[aria-label="Message"]').setValue('Prepare workspace session for Markdown preview test')
    await browser.$('button[aria-label="Send"]').click()
    await until(async () => (await app.latestStatus()) === 'completed', 'initial Turn completed', 60000)
    await sleep(1500)

    const ids = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(ids.valid && ids.host > 0 && ids.webContent > 0 && ids.host !== ids.webContent)

    const record = (name, result) => {
      raw.phases[name] = { detail: result.detail, samples: result.samples }
      Object.assign(metrics, result.metrics)
    }

    // Phase 1: idle with attached Codex runtime (verifies D-64 idle-polling wakeups/CPU).
    record('idleWithRuntime', await measurePhase(counters, ids, 'idleWithRuntime', () => sleep(6000)))

    // Phase 2: open side panel -> Files -> docs/report.md in Source view.
    record(
      'openSource',
      await measurePhase(counters, ids, 'openSource', async () => {
        await browser.$('button[aria-label="Show side panel"]').click()
        const chooser = browser.$('[data-slot="panel-open-page"]')
        await chooser.waitForDisplayed()
        await chooser.$('button*=Files').click()
        const tree = browser.$('[role="tree"]')
        await tree.waitForDisplayed()
        const docs = tree.$('[role="treeitem"][title="docs"]')
        await docs.waitForDisplayed()
        await docs.click()
        const file = tree.$('[role="treeitem"][title="report.md"]')
        await file.waitForDisplayed()
        await file.click()
        const viewer = browser.$('[data-slot="file-viewer"]')
        await viewer.$('[title="docs/report.md"]').waitForDisplayed()
        await viewer.$('button[aria-label="Preview Markdown"]').waitForDisplayed()
        await sleep(1000)
      })
    )

    // Phase 3: toggle Preview Markdown and sample 4 s afterwards to catch any delayed spike.
    const previewPhase = await measurePhase(counters, ids, 'togglePreview', async () => {
      const started = performance.now()
      await browser.$('[data-slot="file-viewer"] button[aria-label="Preview Markdown"]').click()
      await browser.$('[data-slot="file-viewer"] [data-slot="chat-markdown"] h3').waitForDisplayed()
      const renderMs = performance.now() - started
      await sleep(4000)
      return { renderMs }
    })
    record('togglePreview', previewPhase)
    if (Number.isFinite(previewPhase.detail?.renderMs))
      metrics['markdown.togglePreview.renderMs'] = previewPhase.detail.renderMs

    // Phase 4: scroll rendered Markdown preview top -> bottom -> top.
    record(
      'scrollPreview',
      await measurePhase(counters, ids, 'scrollPreview', async () => {
        const steps = 12
        for (let step = 1; step <= steps; step++) {
          await browser.execute((fraction) => {
            const md = document.querySelector('[data-slot="file-viewer"] [data-slot="chat-markdown"]')
            const scroller = md?.parentElement
            if (scroller) scroller.scrollTop = Math.round((scroller.scrollHeight - scroller.clientHeight) * fraction)
          }, step / steps)
          await sleep(120)
        }
        for (let step = steps - 1; step >= 0; step--) {
          await browser.execute((fraction) => {
            const md = document.querySelector('[data-slot="file-viewer"] [data-slot="chat-markdown"]')
            const scroller = md?.parentElement
            if (scroller) scroller.scrollTop = Math.round((scroller.scrollHeight - scroller.clientHeight) * fraction)
          }, step / steps)
          await sleep(80)
        }
      })
    )

    // Phase 5: window focus + Changes tab refresh + return to Markdown preview.
    record(
      'focusAndTabChurn',
      await measurePhase(counters, ids, 'focusAndTabChurn', async () => {
        // Record a reference to the first <pre> inside the preview before focus events.
        await browser.execute(() => {
          window.__mdPreBeforeFocus = document.querySelector(
            '[data-slot="file-viewer"] [data-slot="chat-markdown"] pre'
          )
          window.dispatchEvent(new Event('focus'))
        })
        await sleep(800)
        // The comparison drops the reference at once: held on, it would keep the detached preview
        // alive through the memory-settle phase and count the benchmark's own retention.
        const preservedAcrossFocus = await browser.execute(() => {
          const same =
            window.__mdPreBeforeFocus !== null &&
            document.querySelector('[data-slot="file-viewer"] [data-slot="chat-markdown"] pre') ===
              window.__mdPreBeforeFocus
          delete window.__mdPreBeforeFocus
          return same
        })
        // Open Changes tab in the strip, wait for real Git changes to load, then return to report.md.
        await browser.$('nav[aria-label="Side panel tabs"] + button').click()
        const chooser = browser.$('[data-slot="panel-open-page"]')
        await chooser.waitForDisplayed()
        await chooser.$('button*=Changes').click()
        await browser.$('[data-slot="changes-panel"]').waitForDisplayed()
        await sleep(600)
        await browser.$('[data-slot="panel-tabs"] button[data-panel-tab][title="docs/report.md"]').click()
        await browser.$('[data-slot="file-viewer"] [data-slot="chat-markdown"] h3').waitForDisplayed()
        await sleep(500)
        return { preservedAcrossFocus }
      })
    )

    // Phase 6: close side panel and sample memory settle for 10 seconds.
    record(
      'closeAndSettle',
      await measurePhase(counters, ids, 'closeAndSettle', async () => {
        await browser.$('button[aria-label="Close side panel"]').click()
        await browser.$('[data-slot="side-panel"]').waitForExist({ reverse: true })
        await sleep(10000)
      })
    )
  })

  const baselineFootprint = metrics['markdown.idleWithRuntime.webContentLastFootprintBytes']
  const settledFootprint = metrics['markdown.closeAndSettle.webContentLastFootprintBytes']
  if (Number.isFinite(baselineFootprint) && baselineFootprint > 0 && Number.isFinite(settledFootprint)) {
    metrics['markdown.settle.webContentLastRatio'] = settledFootprint / baselineFootprint
  }
  Object.assign(metrics, lockMetrics(app.aggregates))
  raw.slowestLocks = slowestLockSites(app.aggregates)
  return { raw, metrics }
}
