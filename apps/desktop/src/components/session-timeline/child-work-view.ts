// View types for a child in the parent's conversation: a provider's own subagent (GEN-68) or a
// delegated task (GEN-69). They describe what the entry shows, not engine state.

/**
 * The spec's child states (docs/specs/provider-subagents.md). `ended`: the provider reports no
 * outcome and the child can no longer be working. `unknown`: observation ended without one.
 */
export type ChildWorkState = 'running' | 'waiting' | 'completed' | 'failed' | 'stopped' | 'ended' | 'unknown'

/**
 * Who answered a delegated child's Request, and for an approval how (GEN-69, pending): the user
 * in the dock, or the parent's agent with `task_answer`.
 */
export type ChildWorkAnswer = { by: 'you' | 'agent'; decision?: 'allowed' | 'denied' }

/** Facts a provider cannot report, which the entry says once instead of leaving a gap. */
export type ChildWorkUnreportedFact = 'brief' | 'messages' | 'outcome'

export type ChildWorkView = {
  id: string
  /** The provider's name for it: "Ping", "Find where the reader handles errors". */
  title: string
  /** The provider's kind for it when reported ("Explore"); the entry says "Subagent" otherwise. */
  role?: string
  /** A delegated task's child (GEN-69): its title alone names it, with no kind before it. */
  delegated?: boolean
  state: ChildWorkState
  /** What the child waits on while `waiting`. */
  waitingFor?: 'approval' | 'answer'
  /** It outlived the Turn that launched it, or its provider launched it in the background; still a subagent. */
  background?: boolean
  /** A Stop was sent; `unconfirmed` once the provider has not confirmed it in time. */
  stop?: 'sent' | 'unconfirmed'
  /** Why an `unknown` child has no end: the app restarted, its provider process ended, or its Turn did. */
  lostAt?: 'restart' | 'process' | 'turn'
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
  /**
   * Model and usage when the provider reported them: "Haiku 5.5 · 18k tokens". A delegated child
   * shows its model id and effort: "claude-opus-5-5 · High".
   */
  usageLabel?: string
  /** The facts its provider cannot report, named with the provider: "Antigravity". */
  unreported?: { providerName: string; facts: readonly ChildWorkUnreportedFact[] }
}
