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

/**
 * Variant B's second line: which Turns belong where. In the source the marker sits after the
 * latest Turn at the time of forking, while the fork may start at an earlier reply, so it says
 * only what the fork holds. A deleted fork holds nothing to explain, so it has no second line.
 */
export function forkMarkerBoundary(marker: ForkMarkerView) {
  if (marker.direction === 'from')
    return marker.title
      ? `The Turns above are from ${marker.title}. This fork's own turns start here.`
      : "The Turns above are from the deleted session. This fork's own turns start here."
  return marker.title ? "The fork holds this Session's Turns up to the reply it was forked from." : undefined
}

/** The inherited Turns folded behind one line (variant B). */
export function inheritedFoldLabel(count: number, sourceTitle?: string) {
  const turns = count === 1 ? '1 earlier Turn' : `${count} earlier Turns`
  return sourceTitle ? `${turns} from ${sourceTitle}` : `${turns} from the deleted session`
}

export function carriedForkLine(carried: CarriedForkView) {
  return `Brought back from ${carried.forkTitle}`
}

/**
 * The receipt's note when the message that carried a fork may not have arrived. It says only what
 * was attached; whether the provider received it is what is uncertain.
 */
export function carriedForkUncertainNote(carried: CarriedForkView) {
  return `The context from ${carried.forkTitle} was attached to this message and is not attached again.`
}
