import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { stats } from '../../scripts/measurement-summary.mjs'
import { MeasuredApp } from './measurement-app.mjs'
import { appearanceEnvironment, applyMeasuredAppearance } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { composerReady } from './measurement-page.mjs'

/** Opening and closing the test window bracket device-wide counters on the same desktop. */
export async function idleWindow({ service, binary, root, fixtures, index }) {
  const workspace = await fixtures.workspace()
  const counters = await macCounters(workspace)
  const app = new MeasuredApp({ service, binary, root, fixtures, id: `idle-window-${index}`, workspace })
  Object.assign(app.environment, appearanceEnvironment())
  const raw = {}
  const metrics = {}
  async function sample(name, seconds, processes) {
    const samples = []
    const start = performance.now()
    for (let i = 0; i <= seconds / 2; i++) {
      if (i) await sleep(2000)
      samples.push({ elapsedMs: performance.now() - start, ...(await counters(processes)) })
    }
    raw[name] = samples
    for (const field of ['deviceGpuPercent', 'deviceBatteryWatts']) {
      const { median } = stats(samples.map((s) => s[field]))
      if (median !== null) metrics[`idle.${name}.${field}`] = median
    }
  }
  await sample('closedBefore', 16)
  await app.measure(async () => {
    await composerReady(app.browser)
    raw.appearance = await applyMeasuredAppearance(app)
    await sleep(6000)
    const ids = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(ids.valid && ids.host > 0 && ids.webContent > 0 && ids.host !== ids.webContent)
    // No renderer polling or animation-frame probe during the forty-second open phase.
    await sample('open', 40, ids)
  })
  await sample('closedAfter', 16)
  return { raw, metrics }
}
