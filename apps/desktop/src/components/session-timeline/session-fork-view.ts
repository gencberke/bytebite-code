// Pending (GEN-67): what the timeline shows of a Session fork (docs/specs/session-fork.md). Nothing
// is wired yet; the screens will map the fork lineage and return transfers onto these.

/** Fork from this response on a settled reply that is a fork point. */
export type ForkReplyActionView = {
  /** `busy` while the fork is being created; the fork opens when it is saved. */
  state: 'ready' | 'busy'
}

/**
 * The marker after a fork's inherited history ("Forked from") and after the source's latest Turn
 * at the time of forking ("Forked to"). The other Session's title is absent once it was deleted,
 * and the marker then offers nothing to open.
 */
export type ForkMarkerView = {
  direction: 'from' | 'to'
  /** The other Session's title; absent once it was deleted. */
  title?: string
}

/** The source's message that carried a fork brought back. */
export type CarriedForkView = {
  forkTitle: string
}
