/**
 * A page shares the window's thread, so one that never yields freezes the app. Pages open by
 * themselves, which would freeze it again on every start. A page is noted before it runs and
 * cleared once the window still answers; one left noted waits for the reader.
 */
const key = 'bytebite-code.starting-pages'

function read(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(key) ?? '[]')
    return Array.isArray(saved) ? saved.filter((path) => typeof path === 'string') : []
  } catch {
    return []
  }
}

const starting = new Set(read())
const suspects = new Set(starting)

function save() {
  try {
    if (starting.size) localStorage.setItem(key, JSON.stringify([...starting]))
    else localStorage.removeItem(key)
  } catch {
    // Without storage the page still runs; only the note for the next start is lost.
  }
}

export const stoppedTheApp = (path: string) => suspects.has(path)

export function pageStarting(path: string) {
  starting.add(path)
  save()
}

export function pageStarted(path: string) {
  suspects.delete(path)
  if (starting.delete(path)) save()
}
