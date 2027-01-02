import { defaultActivityGrouping, type ActivityGrouping } from '../lib/activity-grouping.ts'
import {
  computerNameChoices,
  defaultSessionCards,
  harnessPlaces,
  sessionCardLayouts,
  type SessionCardPreferences
} from '../lib/session-card-layout.ts'
import { readProjectSorts, type ProjectSortChoices } from '../lib/project-sort.ts'
import type { CommandReceipt } from '../generated/contracts'

/** What the sidebar lists: Sessions under their Projects, or every Session by activity. */
export type SidebarView = 'projects' | 'activity'

/** The user's saved sidebar choices (activity-view.md). */
export type SidebarPreferences = {
  view: SidebarView
  activityGrouping: ActivityGrouping
  cards: SessionCardPreferences
  /** Absent while every Project keeps the default order. */
  projectSort?: ProjectSortChoices
}

export const defaultSidebarPreferences: SidebarPreferences = {
  view: 'projects',
  activityGrouping: defaultActivityGrouping,
  cards: defaultSessionCards
}

/** Keep an existing single choice until the user changes it. No write is needed on startup. */
function readGrouping(stored: Record<string, unknown>): ActivityGrouping {
  const grouping = stored.activityGrouping
  if (grouping && typeof grouping === 'object' && !Array.isArray(grouping)) {
    const { attention, lastActivity } = grouping as Record<string, unknown>
    return {
      attention: typeof attention === 'boolean' ? attention : defaultActivityGrouping.attention,
      lastActivity: typeof lastActivity === 'boolean' ? lastActivity : defaultActivityGrouping.lastActivity
    }
  }
  if (stored.activityOrder === 'attention') return { attention: true, lastActivity: false }
  if (stored.activityOrder === 'last-activity') return { attention: false, lastActivity: true }
  return defaultActivityGrouping
}

function readCards(value: unknown): SessionCardPreferences {
  const { layout, harness, computerNames } = (value && typeof value === 'object' ? value : {}) as Record<
    string,
    unknown
  >
  return {
    layout: sessionCardLayouts.find((id) => id === layout) ?? defaultSessionCards.layout,
    harness: harnessPlaces.find((id) => id === harness) ?? defaultSessionCards.harness,
    computerNames: computerNameChoices.find((id) => id === computerNames) ?? defaultSessionCards.computerNames
  }
}

/** Reads a stored value leniently: a field that does not decode keeps its default. */
export function sidebarPreferencesFromSetting(value: unknown): SidebarPreferences {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return defaultSidebarPreferences
  const stored = value as Record<string, unknown>
  const projectSort = readProjectSorts(stored.projectSort)
  return {
    view: stored.view === 'activity' ? 'activity' : 'projects',
    activityGrouping: readGrouping(stored),
    cards: readCards(stored.cards),
    ...(projectSort && { projectSort })
  }
}

/**
 * The sidebar view, Activity grouping, card layout and Project orders. A choice shows at once and is saved; a refused or failed save
 * returns the sidebar to the last saved choice, and the returned receipt says why.
 */
export interface SidebarPreferencesSource {
  read(): SidebarPreferences
  subscribe(listener: () => void): () => void
  choose(patch: Partial<SidebarPreferences>): Promise<CommandReceipt>
}
