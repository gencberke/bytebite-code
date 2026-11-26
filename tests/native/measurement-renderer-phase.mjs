import { withHistoryResources } from './history-resource-sampling.mjs'
import { deviceEnergy } from './measurement-macos.mjs'

const median = (values) => {
  if (!values.length) return null
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2
}

export async function measureRendererPhase(app, sampleCounters, body) {
  await withHistoryResources(app, body, sampleCounters)
  const { samples, peakRssBytes } = app.result.resources
  const cpu = (sample, role) => sample.processes.find((process) => process.role === role).cpuMilliseconds
  const first = samples[0]
  const last = samples.at(-1)
  const durationMs = last.elapsedMs - first.elapsedMs
  const durationSec = Math.max(0.001, durationMs / 1000)
  const gpuValues = samples.map((sample) => sample.counters?.deviceGpuPercent).filter((value) => Number.isFinite(value))
  const wattValues = samples
    .map((sample) => sample.counters?.deviceBatteryWatts)
    .filter((value) => Number.isFinite(value))
  const roleStats = (role) => {
    const start = first.counters?.[role]
    const end = last.counters?.[role]
    const psCpuMs = Math.max(0, cpu(last, role) - cpu(first, role))
    const machCpuMs =
      Number.isFinite(start?.cpuMs) && Number.isFinite(end?.cpuMs) ? Math.max(0, end.cpuMs - start.cpuMs) : null
    const idleWakeupsPerSec =
      Number.isFinite(start?.idleWakeups) && Number.isFinite(end?.idleWakeups)
        ? Math.max(0, end.idleWakeups - start.idleWakeups) / durationSec
        : null
    const energyJ =
      start?.energyNj > 0 && end?.energyNj >= start.energyNj ? (end.energyNj - start.energyNj) / 1e9 : null
    const footprints = samples
      .map((sample) => sample.counters?.[role]?.footprintBytes)
      .filter((value) => Number.isFinite(value))
    return {
      cpuMsPerSec: (machCpuMs ?? psCpuMs) / durationSec,
      idleWakeupsPerSec,
      energyJ,
      peakFootprintBytes: footprints.length ? Math.max(...footprints) : null
    }
  }
  const host = roleStats('host')
  const webContent = roleStats('webContent')
  return {
    durationMs,
    ...deviceEnergy(samples),
    hostPeakFootprintBytes: host.peakFootprintBytes,
    hostCpuMs: cpu(last, 'host') - cpu(first, 'host'),
    webContentCpuMs: cpu(last, 'webContent') - cpu(first, 'webContent'),
    webContentPeakRssBytes: peakRssBytes.webContent,
    deviceGpuMedianPercent: median(gpuValues),
    deviceGpuPeakPercent: gpuValues.length ? Math.max(...gpuValues) : null,
    deviceBatteryMedianWatts: median(wattValues),
    hostCpuMsPerSec: host.cpuMsPerSec,
    webContentCpuMsPerSec: webContent.cpuMsPerSec,
    hostIdleWakeupsPerSec: host.idleWakeupsPerSec,
    webContentIdleWakeupsPerSec: webContent.idleWakeupsPerSec,
    hostEnergyJ: host.energyJ,
    webContentEnergyJ: webContent.energyJ,
    webContentPeakFootprintBytes: webContent.peakFootprintBytes,
    samples
  }
}
