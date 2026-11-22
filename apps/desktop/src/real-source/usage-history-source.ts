import type { UsageHistorySource, UsageHistoryState } from '../app-source/usage-history-source'
import type { UsageHistory, UsageHistoryQuery, UsagePeriod } from '../generated/contracts'

/**
 * Reads token and cost history on demand. Each period keeps its latest result for the application
 * run, so switching back shows it at once while it is read again. A read that finishes after the
 * period changed still updates its own period's result.
 */
export class RealUsageHistory implements UsageHistorySource {
  // T3 Code opens its Usage page on 30 days.
  private period: UsagePeriod = 'past30Days'
  private readonly results = new Map<UsagePeriod, UsageHistory>()
  private readonly errors = new Map<UsagePeriod, string>()
  private readonly reading = new Set<UsagePeriod>()
  private state: UsageHistoryState = { period: this.period, reading: false }
  private readonly listeners = new Set<() => void>()
  private readonly readHistory: (query: UsageHistoryQuery) => Promise<UsageHistory>
  private closed = false

  constructor(readHistory: (query: UsageHistoryQuery) => Promise<UsageHistory>) {
    this.readHistory = readHistory
  }

  read = () => this.state

  subscribe = (listener: () => void) => {
    if (!this.closed) this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  open = () => this.load(this.period)

  refresh = () => this.load(this.period)

  choosePeriod = (period: UsagePeriod) => {
    if (period === this.period) return
    this.period = period
    this.publish()
    this.load(period)
  }

  close() {
    this.closed = true
    this.listeners.clear()
  }

  private load(period: UsagePeriod) {
    // One read per period at a time; Refresh during a read waits for that read.
    if (this.closed || this.reading.has(period)) return
    this.reading.add(period)
    this.publish()
    this.readHistory({ period })
      .then(
        (history) => {
          this.results.set(period, history)
          this.errors.delete(period)
        },
        (error: unknown) => {
          const message = error instanceof Error ? error.message : typeof error === 'string' ? error : ''
          this.errors.set(period, message || 'Usage history could not be read.')
        }
      )
      .finally(() => {
        this.reading.delete(period)
        this.publish()
      })
  }

  private publish() {
    if (this.closed) return
    const period = this.period
    this.state = {
      period,
      history: this.results.get(period),
      reading: this.reading.has(period),
      error: this.errors.get(period)
    }
    for (const listener of this.listeners) listener()
  }
}
