import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { stats } from '../../scripts/measurement-summary.mjs'
import { MeasuredApp } from './measurement-app.mjs'
import { appearanceEnvironment, applyMeasuredAppearance } from './measurement-appearance.mjs'
import { deviceEnergy, macCounters } from './measurement-macos.mjs'
import { composerReady } from './measurement-page.mjs'

function positiveInt(name, fallback) {
  const raw = process.env[name]
  if (raw === undefined) return fallback
  const value = Number(raw)
  if (!/^\d+$/.test(raw) || value < 2 || value > 600)
    throw new Error(`${name} needs a whole number of seconds from 2 to 600, not '${raw}'`)
  return value
}

/**
 * Compute per-second rates and peaks for a sampled phase. All rate metrics use
 * elapsed wall time between the first and last valid sample in the phase so
 * comparisons stay fair across different sample lengths.
 */
function summarizeProcessPhase(samples, prefix, metrics) {
  for (const [field, value] of Object.entries(deviceEnergy(samples))) metrics[`idle.${prefix}.${field}`] = value
  for (const field of ['deviceGpuPercent', 'deviceBatteryWatts']) {
    const { median } = stats(samples.map((sample) => sample[field]))
    if (median !== null) metrics[`idle.${prefix}.${field}`] = median
  }
  const hidValues = samples.map((sample) => sample.hidIdleSeconds).filter(Number.isFinite)
  if (hidValues.length > 1) {
    let resets = 0
    for (let i = 1; i < hidValues.length; i++) if (hidValues[i] < hidValues[i - 1]) resets++
    metrics[`idle.${prefix}.hidResets`] = resets
  }
  const roles = ['host', 'webContent', 'webkitGpu', 'windowServer']
  for (const role of roles) {
    const valid = samples.filter((sample) => sample[role]?.footprintBytes !== undefined)
    if (!valid.length) continue
    const footprints = valid.map((sample) => sample[role].footprintBytes)
    metrics[`idle.${prefix}.${role}FootprintBytes`] = stats(footprints).median
    metrics[`idle.${prefix}.${role}PeakFootprintBytes`] = Math.max(...footprints)
    if (valid.length >= 2) {
      const first = valid[0]
      const last = valid.at(-1)
      const seconds = (last.elapsedMs - first.elapsedMs) / 1000
      if (seconds > 0) {
        if (first[role].energyNj > 0 && last[role].energyNj >= first[role].energyNj)
          metrics[`idle.${prefix}.${role}EnergyJ`] = (last[role].energyNj - first[role].energyNj) / 1e9
        if (Number.isFinite(first[role].cpuMs) && Number.isFinite(last[role].cpuMs))
          metrics[`idle.${prefix}.${role}CpuMsPerSec`] = Math.max(0, last[role].cpuMs - first[role].cpuMs) / seconds
        if (Number.isFinite(first[role].idleWakeups) && Number.isFinite(last[role].idleWakeups))
          metrics[`idle.${prefix}.${role}IdleWakeupsPerSec`] =
            Math.max(0, last[role].idleWakeups - first[role].idleWakeups) / seconds
      }
    }
  }
}

/** Opening and closing the test window bracket device-wide counters on the same desktop. */
export async function idleWindow({ service, binary, root, fixtures, index }) {
  const openSeconds = positiveInt('BYTEBITE_CODE_MEASURE_IDLE_SECONDS', 40)
  const bracketSeconds = positiveInt('BYTEBITE_CODE_MEASURE_BRACKET_SECONDS', 16)
  const workspace = await fixtures.workspace()
  const counters = await macCounters(workspace)
  const app = new MeasuredApp({ service, binary, root, fixtures, id: `idle-window-${index}`, workspace })
  Object.assign(app.environment, appearanceEnvironment())
  const raw = { timing: { openSeconds, bracketSeconds } }
  const metrics = {}
  async function sample(name, seconds, processes) {
    const samples = []
    const start = performance.now()
    const steps = Math.max(1, Math.floor(seconds / 2))
    for (let i = 0; i <= steps; i++) {
      if (i) await sleep(2000)
      samples.push({ elapsedMs: performance.now() - start, ...(await counters(processes)) })
    }
    raw[name] = samples
    summarizeProcessPhase(samples, name, metrics)
  }
  await sample('closedBefore', bracketSeconds)
  await app.measure(async () => {
    await composerReady(app.browser)
    raw.appearance = await applyMeasuredAppearance(app)
    await sleep(6000)
    const ids = JSON.parse(await readFile(join(app.control, 'renderer-process.json'), 'utf8'))
    assert.ok(ids.valid && ids.host > 0 && ids.webContent > 0 && ids.host !== ids.webContent)
    // No renderer polling or animation-frame probe during the open phase.
    await sample('open', openSeconds, ids)
  })
  await sample('closedAfter', bracketSeconds)

  // Subtract the bracket average (before & after the window was open) so desktop
  // baseline noise is separated from the window's own GPU and WindowServer delta.
  for (const field of ['deviceGpuPercent', 'windowServerCpuMsPerSec']) {
    const before = metrics[`idle.closedBefore.${field}`]
    const after = metrics[`idle.closedAfter.${field}`]
    const open = metrics[`idle.open.${field}`]
    if (Number.isFinite(open) && (Number.isFinite(before) || Number.isFinite(after))) {
      const baseline = Number.isFinite(before) && Number.isFinite(after) ? (before + after) / 2 : (before ?? after)
      metrics[`idle.delta.${field}`] = open - baseline
    }
  }
  return { raw, metrics }
}
