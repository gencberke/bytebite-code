export const HISTORY_CACHE_BYTES = 16 * 1024 * 1024
export const HISTORY_CACHE_ENTRIES = 1000
const encoder = new TextEncoder()

export type HistoryCacheCost = { bytes: number; entries: number }
export const historyEncodedBytes = (value: unknown) => encoder.encode(JSON.stringify(value)).byteLength
export class HistoryCacheLimitError extends Error {}

/** One selected history view shares this budget across all page and text caches. */
export class HistoryCacheBudget {
  private owners = new Map<object, HistoryCacheCost>()
  private total: HistoryCacheCost = { bytes: 0, entries: 0 }
  /** One transient full-body replacement across every view sharing this budget. */
  readonly construction = new HistoryReadPool(1)

  usage() {
    return { ...this.total }
  }
  replace(owner: object, cost: HistoryCacheCost) {
    if (!Number.isSafeInteger(cost.bytes) || !Number.isSafeInteger(cost.entries) || cost.bytes < 0 || cost.entries < 0)
      throw new Error('Invalid retained history cost')
    const previous = this.owners.get(owner) ?? { bytes: 0, entries: 0 }
    const next = {
      bytes: this.total.bytes - previous.bytes + cost.bytes,
      entries: this.total.entries - previous.entries + cost.entries
    }
    if (next.bytes > HISTORY_CACHE_BYTES || next.entries > HISTORY_CACHE_ENTRIES)
      throw new HistoryCacheLimitError('The visible history exceeds its retained window')
    this.total = next
    if (cost.bytes || cost.entries) this.owners.set(owner, { ...cost })
    else this.owners.delete(owner)
  }
}

/** Pending reads from previous selections still occupy a slot until they settle. */
export class HistoryReadPool {
  private count = 0
  private readonly capacity: number
  private waiting: { signal: AbortSignal; admit: (release: (() => void) | undefined) => void; cancel: () => void }[] =
    []
  constructor(capacity = 4) {
    if (!Number.isInteger(capacity) || capacity < 1) throw new Error('Invalid history read capacity')
    this.capacity = capacity
  }
  usage() {
    return this.count
  }
  private reserve() {
    this.count++
    let released = false
    return () => {
      if (released) return
      released = true
      this.count--
      this.drain()
    }
  }
  private drain() {
    while (this.count < this.capacity && this.waiting.length) {
      const next = this.waiting.shift()!
      next.signal.removeEventListener('abort', next.cancel)
      if (!next.signal.aborted) next.admit(this.reserve())
      else next.admit(undefined)
    }
  }
  acquire() {
    if (this.count >= this.capacity || this.waiting.length) throw new Error('Too many pending history reads')
    return this.reserve()
  }
  /** A bounded queue removes cancelled waiters immediately, before transport starts. */
  wait(signal: AbortSignal): Promise<(() => void) | undefined> {
    if (signal.aborted) return Promise.resolve(undefined)
    if (this.count < this.capacity && !this.waiting.length) return Promise.resolve(this.reserve())
    if (this.waiting.length >= 64) return Promise.reject(new Error('Too many queued history reads'))
    return new Promise((admit) => {
      const entry = {
        signal,
        admit,
        cancel: () => {
          const index = this.waiting.indexOf(entry)
          if (index >= 0) this.waiting.splice(index, 1)
          signal.removeEventListener('abort', entry.cancel)
          admit(undefined)
        }
      }
      this.waiting.push(entry)
      signal.addEventListener('abort', entry.cancel, { once: true })
    })
  }
}
