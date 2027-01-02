// The sidebar's own words: its section and action labels, and how long ago a row was active.

import type { ProjectSort } from '@/lib/project-sort'

export const sidebarLabels = {
  sessions: 'Sessions',
  newSession: 'New session',
  extensions: 'Extensions',
  pinned: 'Pinned',
  projects: 'Projects',
  addProject: 'Add project',
  sortSessions: 'Sort sessions',
  recents: 'Recents',
  newProjectless: 'New session without a project',
  /** Folds a group's list back to its first Sessions. */
  showLess: 'Show less'
}

export const projectSortLabels: Record<ProjectSort, string> = {
  created: 'Date created',
  activity: 'Last activity',
  name: 'Name'
}

/** Reveals the next page of a group's Sessions; the count is how many the next page adds (after T3 Code). */
export function showMoreSessions(count: number) {
  return `Show ${count} more`
}

/** The Activity view's sections: by attention, then the Working section and date groups by last activity. */
export const activityLabels = {
  offline: 'Offline',
  local: 'This computer',
  needsYou: 'Needs you',
  working: 'Working',
  done: 'Done',
  recent: 'Recent',
  today: 'Today',
  yesterday: 'Yesterday',
  /** The second line of a card whose Session has no Project, as the Project picker says it. */
  withoutProject: 'Without a project'
}

// Reuse the three formats across sidebar updates. Format the local calendar fields in UTC
// so the formatters do not retain a stale time zone when the user travels.
const dateFields = { weekday: 'long', month: 'long', day: 'numeric', timeZone: 'UTC' } as const
const weekday = new Intl.DateTimeFormat(undefined, { weekday: 'long', timeZone: 'UTC' })
const date = new Intl.DateTimeFormat(undefined, dateFields)
const dateWithYear = new Intl.DateTimeFormat(undefined, { ...dateFields, year: 'numeric' })

function calendarDate(local: Date) {
  return Date.UTC(local.getFullYear(), local.getMonth(), local.getDate())
}

/** Count local calendar days, including 23- and 25-hour days at daylight saving changes. */
export function activityDateLabel(dayStartMs: number, todayStartMs: number): string {
  if (dayStartMs >= todayStartMs) return activityLabels.today
  const today = new Date(todayStartMs)
  const day = new Date(dayStartMs)
  const stamp = calendarDate(day)
  const daysAgo = (calendarDate(today) - stamp) / 86_400_000
  if (daysAgo === 1) return activityLabels.yesterday
  const daysSinceMonday = (today.getDay() + 6) % 7
  if (daysAgo <= daysSinceMonday) return weekday.format(stamp)
  return (day.getFullYear() === today.getFullYear() ? date : dateWithYear).format(stamp)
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

/** What a computer's row says of its Sessions: "1 needs you, 2 working". */
export function workSummary(needsYou = 0, working = 0) {
  return [needsYou ? `${needsYou} ${needsYou === 1 ? 'needs' : 'need'} you` : '', working ? `${working} working` : '']
    .filter(Boolean)
    .join(', ')
}
