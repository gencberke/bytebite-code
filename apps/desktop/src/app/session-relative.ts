import type { SessionController } from './session-controller.ts'
import type { SessionSummary } from '../generated/contracts'

// Share simultaneous fork marker and message reference reads. Only confirmed deletions survive a completed read.
const relatives = new WeakMap<
  SessionController,
  {
    epoch?: string
    reads: Map<string, Promise<SessionSummary | null>>
  }
>()

export function readRelative(controller: SessionController, id: string, epoch?: string) {
  let cache = relatives.get(controller)
  if (!cache || cache.epoch !== epoch) {
    cache = { epoch, reads: new Map() }
    relatives.set(controller, cache)
  }
  const { reads } = cache
  const existing = reads.get(id)
  if (existing) return existing
  const read = controller.source.historyReader.control(id).then(
    (value) => {
      reads.delete(id)
      return value.summary
    },
    (reason) => {
      if (reason?.code === 'sessionNotFound') {
        if (reads.size > 128) reads.delete(id)
        return null
      }
      reads.delete(id)
      throw reason
    }
  )
  reads.set(id, read)
  return read
}
