import type { UsageHistory, UsagePeriod } from '../generated/contracts'

/** The Settings Usage page's history read (usage-history spec): the chosen period and its latest result. */
export type UsageHistoryState = {
  period: UsagePeriod
  /** The latest read of the chosen period in this application run, kept while a newer read runs. */
  history?: UsageHistory
  /** The chosen period is being read or is waiting for the current scan to finish. */
  reading: boolean
  /** The latest read of the chosen period failed. */
  error?: string
}

export interface UsageHistorySource {
  read(): UsageHistoryState
  subscribe(listener: () => void): () => void
  /** The first history tab opened on this visit: read the chosen period again, showing the earlier result meanwhile. */
  open(): void
  choosePeriod(period: UsagePeriod): void
  refresh(): void
}
