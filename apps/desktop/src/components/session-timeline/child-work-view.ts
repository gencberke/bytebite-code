// View types for a child in the parent's conversation: a provider's own subagent (GEN-68) or a
// delegated task (GEN-69). They describe what the entry shows, not engine state.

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
  /** The provider's role, such as "Explore". Omitted on chat rows when unreported. */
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
  /** The last completed public message of the current run. */
  progress?: string
  /** What it does right now: its latest tool call, or its latest message before it made one. */
  activity?: string
  /** The brief it was given. */
  brief?: string
  /** Its reported result or summary, once it settled. */
  result?: string
  /** Why it failed, when the provider said. */
  failure?: string
  /** The child's reported model and reasoning effort, independent of the parent's selection. */
  model?: string
  effortLabel?: string
  tokensLabel?: string
  /** The facts its provider cannot report, named with the provider: "Antigravity". */
  unreported?: { providerName: string; facts: readonly ChildWorkUnreportedFact[] }
}
