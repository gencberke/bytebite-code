// The words of Settings' archive rows and the archived list (GEN-45).

export const sessionArchiveLabels = {
  group: 'Archive',
  automatic: 'Archive inactive sessions after',
  automaticDescription:
    'Applies immediately to inactive sessions. Pinned sessions and sessions with work in progress stay active.',
  deleteAfter: 'Delete archived sessions after',
  deleteDescription:
    'Permanently deletes archived sessions, their subagent sessions, history and attachments without confirmation. This includes manual archives and may happen immediately. Project files stay.',
  list: 'Archived sessions',
  listDescription: 'Restore a session to cancel its own timer. A subagent session is still deleted with its parent.',
  loading: 'Reading archived sessions…',
  readFailed: 'Archived sessions could not be read.',
  empty: 'No archived sessions.',
  retry: 'Retry',
  showMore: 'Show more',
  open: 'Open',
  restore: 'Restore',
  undo: 'Undo',
  withoutProject: 'Without a project'
}

/** The Session just archived, beside its Undo. */
export const archivedNow = (title: string) => `Archived “${title}”`

/** An automatic archive period the engine did not save; the last saved period is still in use. */
export function automaticArchiveFailed(error: string | null | undefined, deleting = false): string {
  const reason = error?.trim()
  const prefix = reason ? `${/[.!?]$/.test(reason) ? reason : `${reason}.`} ` : ''
  return `${prefix}Automatic ${deleting ? 'deletion' : 'archive'} could not be saved. Your last saved choice is still in use.`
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
