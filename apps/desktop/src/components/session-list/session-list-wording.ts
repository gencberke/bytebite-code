// The sidebar's own words: its section and action labels, and how long ago a row was active.

export const sidebarLabels = {
  newSession: 'New session',
  pinned: 'Pinned',
  projects: 'Projects',
  addProject: 'Add project',
  recents: 'Recents'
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
