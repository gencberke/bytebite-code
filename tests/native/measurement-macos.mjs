import { execFile } from 'node:child_process'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'

const run = promisify(execFile)

/** Integrate whole-system power over the measured interval using adjacent samples. */
export function deviceEnergy(samples) {
  if (samples.length < 2) return {}
  let previousTime
  let previousWatts
  let joules = 0
  for (const sample of samples) {
    const time = sample.elapsedMs
    const watts = sample.counters?.deviceSystemWatts ?? sample.deviceSystemWatts
    if (!Number.isFinite(time) || !Number.isFinite(watts) || watts <= 0) return {}
    if (previousTime !== undefined) {
      if (time <= previousTime) return {}
      joules += ((watts + previousWatts) / 2) * ((time - previousTime) / 1000)
    }
    previousTime = time
    previousWatts = watts
  }
  const seconds = (previousTime - samples[0].elapsedMs) / 1000
  return { deviceEnergyJ: joules, deviceMeanWatts: joules / seconds }
}

/** Measure the device and, when supplied, the two processes belonging to this window. */
export async function macCounters(workspace) {
  const sampler = join(workspace, 'macos-counters')
  await run('xcrun', [
    'clang',
    '-fobjc-arc',
    '-framework',
    'CoreGraphics',
    '-framework',
    'Foundation',
    '-framework',
    'IOKit',
    fileURLToPath(new URL('./measurement-macos.m', import.meta.url)),
    '-o',
    sampler
  ])
  return async ({ host = 0, webContent = 0, sidebar = false } = {}) =>
    JSON.parse((await run(sampler, [String(host), String(webContent), ...(sidebar ? ['sidebar'] : [])])).stdout)
}
