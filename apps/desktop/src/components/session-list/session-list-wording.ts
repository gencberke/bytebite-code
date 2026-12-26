// The sidebar's own words: its section and action labels, and how long ago a row was active.

export const sidebarLabels = {
  newSession: 'New session',
  dashboard: 'Dashboard',
  extensions: 'Extensions',
  pinned: 'Pinned',
  projects: 'Projects',
  addProject: 'Add project',
  recents: 'Recents',
  newProjectless: 'New session without a project',
  /** Folds a group's list back to its first Sessions. */
  showLess: 'Show less'
}

/** Reveals the next page of a group's Sessions; the count is how many the next page adds (after T3 Code). */
export function showMoreSessions(count: number) {
  return `Show ${count} more`
}

/** The Activity view's sections: by attention, then the Working section and date groups by last activity. */
export const activityLabels = {
  needsYou: 'Needs you',
  working: 'Working',
  recent: 'Recent',
  today: 'Today',
  yesterday: 'Yesterday',
  /** The first line of a card whose Session has no Project, as the Project picker says it. */
  withoutProject: 'Without a project'
}

const dayMs = 86_400_000

/**
 * The heading of a date group in Activity: Today, Yesterday, then the local date, with its year only
 * when it is not this year. Both arguments are the local midnight that starts the day.
 */
export function activityDateLabel(dayStartMs: number, todayStartMs: number): string {
  if (dayStartMs >= todayStartMs) return activityLabels.today
  // Daylight saving makes a day 23 or 25 hours long, so compare calendar dates, not hours.
  const yesterday = new Date(todayStartMs - dayMs / 2)
  const day = new Date(dayStartMs)
  if (
    day.getFullYear() === yesterday.getFullYear() &&
    day.getMonth() === yesterday.getMonth() &&
    day.getDate() === yesterday.getDate()
  )
    return activityLabels.yesterday
  const sameYear = day.getFullYear() === new Date(todayStartMs).getFullYear()
  return day.toLocaleDateString(undefined, {
    weekday: 'long',
    month: 'long',
    day: 'numeric',
    ...(sameYear ? {} : { year: 'numeric' })
  })
}

/** The menu may belong to a different Session than the one showing the notice. */
export function archiveFailed(title: string, error: string | null | undefined): string {
  return [`Could not archive “${title}”.`, error?.trim()].filter(Boolean).join(' ')
}

/** A sidebar choice the engine did not save; the sidebar is back on the last saved choice. */
export function sidebarPreferenceFailed(error: string | null | undefined): string {
  const reason = error?.trim()
  const prefix = reason ? `${/[.!?]$/.test(reason) ? reason : `${reason}.`} ` : ''
  return `${prefix}The sidebar view could not be saved. Your last saved choice is still in use.`
}
/** "now", then minutes, hours and days since the last activity. */
export function activityTimeLabel(timestamp: number, now: number): string {
  const minutes = Math.max(0, Math.floor((now - timestamp) / 60_000))
  if (minutes < 1) return 'now'
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours}h`
  return `${Math.floor(hours / 24)}d`
}

export function copyIdFailed(id: string) {
  return `Could not copy the ID to the clipboard. ID: ${id}`
}
