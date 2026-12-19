// A native scan cannot be withdrawn. Share its slot across palette openings
// and Find so only the latest pending request reaches each native reader.
const pending = new WeakMap<object, Promise<unknown>>()

export async function readSearch<T>(reader: object, current: () => boolean, read: () => Promise<T>) {
  while (pending.has(reader)) {
    await pending.get(reader)!.catch(() => undefined)
    if (!current()) return
  }
  if (!current()) return
  const task = read()
  pending.set(reader, task)
  try {
    return await task
  } finally {
    pending.delete(reader)
  }
}
