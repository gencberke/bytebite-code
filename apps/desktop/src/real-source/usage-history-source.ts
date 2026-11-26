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
  private reading = false
  private queued?: UsagePeriod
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
    return () => {
      this.listeners.delete(listener)
      if (!this.listeners.size) this.queued = undefined
    }
  }

  open = () => void this.load()

  refresh = () => void this.load()

  choosePeriod = (period: UsagePeriod) => {
    if (this.closed || period === this.period) return
    this.period = period
    if (this.reading) this.publish()
    void this.load()
  }

  close() {
    this.closed = true
    this.reading = false
    this.results.clear()
    this.errors.clear()
    this.state = { period: this.period, reading: false }
    this.listeners.clear()
  }

  private async load() {
    if (this.closed) return
    if (this.reading) {
      this.queued = this.period
      return
    }
    this.queued = undefined
    const period = this.period
    this.reading = true
    this.publish()
    try {
      const history = await this.readHistory({ period })
      if (this.closed) return
      this.results.set(period, history)
      this.errors.delete(period)
    } catch (error) {
      if (this.closed) return
      const message = error instanceof Error ? error.message : typeof error === 'string' ? error : ''
      this.errors.set(period, message || 'Usage history could not be read.')
    }
    this.reading = false
    // The engine serializes scans. Skip periods the user already left while this one was running.
    if (this.queued === this.period && this.period !== period) void this.load()
    else this.publish()
  }

  private publish() {
    if (this.closed) return
    const period = this.period
    this.state = {
      period,
      history: this.results.get(period),
      reading: this.reading,
      error: this.errors.get(period)
    }
    for (const listener of this.listeners) listener()
  }
}
