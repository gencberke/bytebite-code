import type { WorkspaceCheckout } from '../generated/contracts'

/**
 * The checkout of each workspace an active Session works in, keyed by workspace: the branch an
 * activity card shows beside its Project. Nothing is read unless someone watches.
 */
export interface SessionCheckoutsSource {
  read(): ReadonlyMap<string, WorkspaceCheckout>
  subscribe(listener: () => void): () => void
  /** Keeps the checkouts current until the returned release is called. */
  watch(): () => void
}
