import { defaultFilters, filterKeys, type FilterPreferences } from '../lib/activity-filters.ts'
import { ViewStore } from './view-store.ts'

// Filters contain computer and project identifiers. Keep them on the viewing device,
// including when another computer owns the sidebar view and grouping.
const key = 'bytebite.activityFilters'
type ActivityView = FilterPreferences & {
  folded: string[]
  /** The Session opened from the filtered list. Opening reads it, which must not take its card away. */
  opened?: string
}
const windows = new WeakMap<Window, ViewStore<ActivityView>>()

function restore(): FilterPreferences {
  try {
    const data = JSON.parse(window.localStorage.getItem(key) ?? 'null')
    if (!Array.isArray(data?.pinned) || !data.filters) return defaultFilters
    const pinned: FilterPreferences['pinned'] = []
    for (const item of data.pinned) {
      if (filterKeys.includes(item) && !pinned.includes(item)) pinned.push(item)
      if (pinned.length === 2) break
    }
    const filters: FilterPreferences['filters'] = {}
    for (const field of filterKeys) {
      const values = data.filters[field]
      if (Array.isArray(values) && values.length && values.every((value) => typeof value === 'string' && value))
        filters[field] = values
    }
    return { pinned, filters }
  } catch {
    return defaultFilters
  }
}

export function activityPreferences() {
  let store = windows.get(window)
  if (!store) {
    store = new ViewStore<ActivityView>({ ...restore(), folded: [] })
    windows.set(window, store)
  }
  return store
}

export function toggleActivitySection(id: string) {
  const store = activityPreferences()
  const view = store.read()
  const folded = view.folded.includes(id) ? view.folded.filter((item) => item !== id) : [...view.folded, id]
  store.publish({ ...view, folded })
}

/** Names a Session or Project across computers, whose own IDs can repeat. */
export function activityKey(computer: string | undefined, id: string) {
  return JSON.stringify([computer || 'local', id])
}

export function keepOpened(opened: string) {
  const store = activityPreferences()
  const view = store.read()
  if (view.opened !== opened && Object.keys(view.filters).length) store.publish({ ...view, opened })
}

/** The kept Session, only while it is still the open one. */
export function keptSession(view: ActivityView, computer: string | undefined, selected: string | undefined) {
  return selected !== undefined && view.opened === activityKey(computer, selected) ? view.opened : undefined
}

export function rememberActivity({ pinned, filters }: FilterPreferences) {
  const store = activityPreferences()
  const current = store.read()
  // A new query or Show must reveal its matches, even in a previously folded section.
  const same = current.filters === filters
  store.publish({ pinned, filters, folded: same ? current.folded : [], opened: same ? current.opened : undefined })
  try {
    window.localStorage.setItem(key, JSON.stringify({ pinned, filters }))
  } catch {
    // Like folded groups, remain usable in a window without local storage.
  }
}
