import type { CommandReceipt } from '../generated/contracts'

/** What the sidebar lists: Sessions under their Projects, or every Session by activity. */
export type SidebarView = 'projects' | 'activity'
/** How Activity orders Sessions: Needs you, Working and Recent; or Working, then date groups. */
export type ActivityOrder = 'attention' | 'last-activity'

/** The user's saved sidebar choices (activity-view.md). */
export type SidebarPreferences = { view: SidebarView; activityOrder: ActivityOrder }

/** Projects until the user picks Activity; Attention on first entering Activity. */
export const defaultSidebarPreferences: SidebarPreferences = { view: 'projects', activityOrder: 'attention' }

/** Reads a stored value leniently: a field that does not decode keeps its default. */
export function sidebarPreferencesFromSetting(value: unknown): SidebarPreferences {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return defaultSidebarPreferences
  const stored = value as Record<string, unknown>
  return {
    view: stored.view === 'activity' ? 'activity' : 'projects',
    activityOrder: stored.activityOrder === 'last-activity' ? 'last-activity' : 'attention'
  }
}

/**
 * The sidebar view and Activity order. A choice shows at once and is saved; a refused or failed save
 * returns the sidebar to the last saved choice, and the returned receipt says why.
 */
export interface SidebarPreferencesSource {
  read(): SidebarPreferences
  subscribe(listener: () => void): () => void
  choose(patch: Partial<SidebarPreferences>): Promise<CommandReceipt>
}
