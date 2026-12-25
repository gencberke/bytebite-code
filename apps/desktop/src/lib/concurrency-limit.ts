/** Hold a slot through completion, including IPC. Cancelled waiters never take a slot. */
export class ConcurrencyLimit {
  private available: number
  private readonly waiting = new Set<() => void>()

  constructor(capacity: number) {
    this.available = capacity
  }

  async run(work: () => Promise<void>, signal?: AbortSignal): Promise<void> {
    if (signal?.aborted) return
    if (this.available) this.available--
    else if (!(await this.wait(signal))) return
    try {
      if (!signal?.aborted) await work()
    } finally {
      const next = this.waiting.values().next().value
      if (next) {
        this.waiting.delete(next)
        next()
      } else this.available++
    }
  }

  private wait(signal?: AbortSignal) {
    return new Promise<boolean>((resolve) => {
      const cancel = () => {
        this.waiting.delete(start)
        resolve(false)
      }
      const start = () => {
        signal?.removeEventListener('abort', cancel)
        resolve(true)
      }
      this.waiting.add(start)
      signal?.addEventListener('abort', cancel, { once: true })
    })
  }
}
