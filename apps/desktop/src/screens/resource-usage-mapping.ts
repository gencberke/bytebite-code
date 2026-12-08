import type {
  ResourceUsageView,
  SessionUsageView,
  SharedRuntimeUsageView
} from '@/components/status-bar/status-bar-view'
import type { ResourceFigures, ResourceUsageSample } from '@/generated/contracts'
import { providerDisplayName, providerMark } from './provider-mapping'

const MB = 1024 * 1024
const GB = 1024 * MB

/** Memory as Activity Monitor writes it: whole megabytes, gigabytes with one decimal. */
export function memoryLabel(bytes: number) {
  return bytes >= GB ? `${(bytes / GB).toFixed(1)} GB` : `${Math.round(bytes / MB)} MB`
}

/** CPU as a percent of one core; absent until measured, never 0% for lack of a reading. */
export function cpuLabel(percent: number | null) {
  return percent === null ? undefined : `${Math.round(percent)}%`
}

const figures = (value: ResourceFigures) => ({
  cpuLabel: cpuLabel(value.cpuPercent),
  memoryLabel: memoryLabel(value.memoryBytes)
})

/**
 * A sample as the status bar's readout shows it (GEN-44, variant A). A runtime with one Session is
 * that Session's row and opens it; one several Sessions share is a row naming them.
 */
export function resourceUsageView(sample: ResourceUsageSample): ResourceUsageView {
  const sessions: SessionUsageView[] = []
  const runtimes: SharedRuntimeUsageView[] = []
  for (const row of sample.rows) {
    const provider = { name: providerDisplayName(row.provider), mark: providerMark(row.provider).mark }
    const [only] = row.sessions
    if (row.sessions.length === 1 && only)
      sessions.push({ id: only.sessionId, title: only.title, provider, ...figures(row.figures) })
    else
      runtimes.push({
        id: row.providerInstance,
        provider,
        sessions: row.sessions.map((session) => ({ id: session.sessionId, title: session.title })),
        ...figures(row.figures)
      })
  }
  const total = sample.total
  return {
    ...(total ? figures(total) : { memoryLabel: '' }),
    sessions,
    runtimes: runtimes.length ? runtimes : undefined,
    unreadProcesses: sample.coverage.kind === 'partial' ? sample.coverage.unread : undefined,
    readError: sample.error,
    windowExcluded: !sample.windowCounted || undefined
  }
}
