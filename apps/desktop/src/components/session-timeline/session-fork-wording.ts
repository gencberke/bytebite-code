// Pending (GEN-67): the words of a Session fork in the timeline. The spec names the marker and the
// action; the deleted-Session lines and the boundary line are proposed for the owner.
import type { CarriedForkView, ForkMarkerView } from './session-fork-view'

export const forkReplyLabel = 'Fork from this response'
export const forkReplyBusyLabel = 'Creating fork…'

/** "Forked from Auth refactor" in a fork, "Forked to Auth refactor fork" in its source. */
export function forkMarkerLead(marker: ForkMarkerView) {
  return marker.direction === 'from' ? 'Forked from' : 'Forked to'
}

/** The marker's sentence once the other Session was deleted. */
export function forkMarkerDeleted(marker: ForkMarkerView) {
  return marker.direction === 'from' ? 'Forked from a deleted session' : 'Forked to a deleted session'
}

/** Variant B's second line: where the boundary between the two histories lies. */
export function forkMarkerBoundary(marker: ForkMarkerView) {
  if (marker.direction === 'from')
    return marker.title
      ? `The Turns above are from ${marker.title}. This fork's own Turns start here.`
      : "The Turns above are from the deleted session. This fork's own Turns start here."
  return 'Turns after this point are not in the fork.'
}

/** The inherited Turns folded behind one line (variant B). */
export function inheritedFoldLabel(count: number, sourceTitle?: string) {
  const turns = count === 1 ? '1 earlier Turn' : `${count} earlier Turns`
  return sourceTitle ? `${turns} from ${sourceTitle}` : `${turns} from the deleted session`
}

export function carriedForkLine(carried: CarriedForkView) {
  return `Brought back from ${carried.forkTitle}`
}

/** The receipt's note when the message that carried a fork may not have arrived. */
export function carriedForkUncertainNote(carried: CarriedForkView) {
  return `The context from ${carried.forkTitle} went with it and is not sent again.`
}
