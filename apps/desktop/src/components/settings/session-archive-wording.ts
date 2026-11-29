// The words of Settings' archive rows and the archived list (GEN-45).

export const automaticArchiveDays = { min: 1, max: 90, prefill: 7 } as const

export const sessionArchiveLabels = {
  group: 'Archive',
  automatic: 'Archive inactive sessions automatically',
  automaticDescription:
    'A session with no activity for the chosen number of days leaves the sidebar. Pinned sessions and sessions with work in progress stay.',
  after: 'Archive after',
  afterDescription: `A whole number of days from ${automaticArchiveDays.min} to ${automaticArchiveDays.max}.`,
  invalidDays: `Enter a whole number of days from ${automaticArchiveDays.min} to ${automaticArchiveDays.max}.`,
  days: 'days',
  list: 'Archived sessions',
  listDescription: 'Archived sessions leave the sidebar and keep their history. Restore one to send to it again.',
  loading: 'Reading archived sessions…',
  readFailed: 'Archived sessions could not be read.',
  empty: 'No archived sessions.',
  retry: 'Retry',
  showMore: 'Show more',
  open: 'Open',
  restore: 'Restore',
  withoutProject: 'Without a project'
}

/** An automatic archive period the engine did not save; the last saved period is still in use. */
export function automaticArchiveFailed(error: string | null | undefined): string {
  const reason = error?.trim()
  const prefix = reason ? `${/[.!?]$/.test(reason) ? reason : `${reason}.`} ` : ''
  return `${prefix}Automatic archive could not be saved. Your last saved choice is still in use.`
}

/** "Archived" with the local date and time it happened, the year only when it is not this year. */
export function archivedAtLabel(archivedAtMs: number, nowMs: number): string {
  const archived = new Date(archivedAtMs)
  const sameYear = archived.getFullYear() === new Date(nowMs).getFullYear()
  const date = archived.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(sameYear ? {} : { year: 'numeric' })
  })
  const time = archived.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
  return `Archived ${date}, ${time}`
}
