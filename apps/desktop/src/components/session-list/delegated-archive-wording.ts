// The copy of the delegated-task archive choice (GEN-69, D-77): archive when they end, stop them
// and archive, or cancel. Results are not sent to the parent's agent either way
// (docs/specs/session-delegation.md, "Stop, Quit, restart, archive and delete").

export function delegatedArchiveTitle(sessionTitle: string): string {
  return `Archive “${sessionTitle}”?`
}

export function delegatedTasksRunning(count: number): string {
  return count === 1
    ? 'This session has a delegated task running.'
    : `This session has ${count} delegated tasks running.`
}

export function delegatedResultsNotSent(count: number): string {
  return count === 1
    ? 'Either way, its result is not sent to this session’s agent.'
    : 'Either way, their results are not sent to this session’s agent.'
}

export function archiveWhenTheyEnd(count: number): string {
  return count === 1 ? 'Archive when it ends' : 'Archive when they end'
}

/** The choice offered again while an archive already waits for the tasks to end. */
export function archiveAlreadyWaits(count: number): string {
  return count === 1 ? 'Its archive already waits for it to end.' : 'Its archive already waits for them to end.'
}

export const stopAndArchive = 'Stop and archive'
export const cancelArchive = 'Cancel archive'

/** The waiting request, in the Session: parallel to the armed usage-limit resume ("Resumes at …"). */
export function archivesWhenTheyEnd(count: number): string {
  return count === 1 ? 'Archives when its delegated task ends.' : 'Archives when its delegated tasks end.'
}

/** True of every way work starts in the Session: a message, an agent's message, a continuation. */
export const newWorkCancels = 'New work here cancels it.'

/** The request ended without an archive. */
export function notArchived(reason: string): string {
  return `Not archived. ${reason}`
}

export const newWorkStarted = 'New work started in this session.'
