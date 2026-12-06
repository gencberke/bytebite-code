// View types for a child in the parent's conversation: a provider's own subagent (GEN-68) or,
// later, a delegated task (GEN-69). They describe what the entry shows, not engine state.
import type { ProviderView } from '@/components/session-list/session-list-view'

/**
 * The spec's child states (docs/specs/provider-subagents.md). `ended`: the provider reports no
 * outcome and the child can no longer be working. `unknown`: observation ended without one.
 */
export type ChildWorkState = 'running' | 'waiting' | 'completed' | 'failed' | 'stopped' | 'ended' | 'unknown'

/** Facts a provider cannot report, which the entry says once instead of leaving a gap. */
export type ChildWorkUnreportedFact = 'brief' | 'messages' | 'outcome'

export type ChildWorkView = {
  id: string
  /** The provider's name for it: "Ping", "Find where the reader handles errors". */
  title: string
  /** The provider's kind for it when reported ("Explore"); the entry says "Subagent" otherwise. */
  role?: string
  state: ChildWorkState
  /** What the child waits on while `waiting`. */
  waitingFor?: 'approval' | 'answer'
  /** It outlived the Turn that launched it and runs as a background task, with Stop. */
  background?: boolean
  /** A Stop was sent; `unconfirmed` once the provider has not confirmed it in time (as a background task). */
  stop?: 'sent' | 'unconfirmed'
  /** Why an `unknown` child has no end: the app restarted, or its provider process ended. */
  lostAt?: 'restart' | 'process'
  /** Running: time since it started, ticking ("1m 4s"). Settled: how long it ran. */
  elapsedLabel?: string
  /** The latest thing it reported doing, while it runs: "Reading src/pty/reader.ts". */
  progress?: string
  /** The brief it was given. */
  brief?: string
  /** Its reported result or summary, once it settled. */
  result?: string
  /** Why it failed, when the provider said. */
  failure?: string
  /** Model and usage when the provider reported them: "Haiku 5.5 · 18k tokens". */
  usageLabel?: string
  /** A child on another provider than its parent (a delegated task) shows that provider's mark. */
  provider?: ProviderView
  /** The facts its provider cannot report, named with the provider: "Antigravity". */
  unreported?: { providerName: string; facts: readonly ChildWorkUnreportedFact[] }
}
