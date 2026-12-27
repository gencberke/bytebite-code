import { datePeriods, filterKeys, type ActivityFilters } from '../lib/activity-filters.ts'
import { ViewStore } from './view-store.ts'

// Filters contain computer and project identifiers. Keep them on the viewing device,
// including when another computer owns the sidebar view and grouping.
const key = 'bytebite.activityFilters'
type ActivityView = {
  filters: ActivityFilters
  folded: string[]
  /** The Session opened from the filtered list. Opening reads it, which must not take its card away. */
  opened?: string
}
const windows = new WeakMap<Window, ViewStore<ActivityView>>()

function restore(): ActivityFilters {
  const filters: ActivityFilters = {}
  try {
    const saved = JSON.parse(window.localStorage.getItem(key) ?? 'null')?.filters
    for (const field of filterKeys) {
      const values = saved?.[field]
      if (!Array.isArray(values) || !values.length || !values.every((value) => typeof value === 'string' && value))
        continue
      if (field !== 'date' || datePeriods.includes(values[0])) filters[field] = values
    }
  } catch {
    // Unreadable choices start over.
  }
  return filters
}

export function activityPreferences() {
  let store = windows.get(window)
  if (!store) {
    store = new ViewStore<ActivityView>({ filters: restore(), folded: [] })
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

export function rememberFilters(filters: ActivityFilters) {
  // A new query or Show must reveal its matches, even in a previously folded section.
  activityPreferences().publish({ filters, folded: [] })
  try {
    window.localStorage.setItem(key, JSON.stringify({ filters }))
  } catch {
    // Like folded groups, remain usable in a window without local storage.
  }
}
