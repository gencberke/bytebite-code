// A folder scan cannot be interrupted mid-read. Serialize preview and
// admission across dialog remounts, dropping expired requests before I/O.
let historyQueue = Promise.resolve()
export function readHistory<T>(current: () => boolean, read: () => Promise<T>) {
  const result = historyQueue.then(() => (current() ? read() : undefined))
  historyQueue = result.then(
    () => undefined,
    () => undefined
  )
  return result
}
