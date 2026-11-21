/**
 * Whether two values hold the same data: plain objects and arrays compare by content, anything
 * else (class instances such as a history view, functions) by identity.
 */
export function sameValue(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((item, i) => sameValue(item, b[i]))
  if (!plain(a) || !plain(b)) return false
  const keys = Object.keys(a)
  return (
    keys.length === Object.keys(b).length &&
    keys.every((key) => key in b && sameValue((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key]))
  )
}

function plain(value: object) {
  const prototype = Object.getPrototypeOf(value)
  return prototype === Object.prototype || prototype === null
}

/**
 * A read-only view one owner publishes for `useSyncExternalStore`. A field whose data did not
 * change keeps its previous value, and a publication that changes no field notifies nobody, so
 * a subscriber renders only when what it reads changed.
 */
export class ViewStore<T extends object> {
  private value: T
  private listeners = new Set<() => void>()

  constructor(initial: T) {
    this.value = initial
  }

  read = () => this.value
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  publish(next: T) {
    const previous = this.value as Record<string, unknown>
    const merged: Record<string, unknown> = {}
    let changed = Object.keys(previous).some((key) => !(key in next) && previous[key] !== undefined)
    for (const [key, value] of Object.entries(next)) {
      if (sameValue(previous[key], value)) merged[key] = previous[key]
      else {
        merged[key] = value
        changed = true
      }
    }
    if (!changed) return
    this.value = merged as T
    for (const notify of this.listeners) notify()
  }

  close() {
    this.listeners.clear()
  }
}
