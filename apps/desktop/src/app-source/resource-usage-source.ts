import type { ResourceUsageSample } from '../generated/contracts'

/**
 * Resource usage (GEN-44): the engine's latest sample of what the app and the provider processes
 * it started use. It samples only while something holds a watch and the window shows.
 */
export interface ResourceUsageSource {
  /** The latest sample, or undefined before the first one. */
  read(): ResourceUsageSample | undefined
  subscribe(listener: () => void): () => void
  /** Held while a tooltip or popover shows the figures; returns the release. */
  watch(): () => void
}
