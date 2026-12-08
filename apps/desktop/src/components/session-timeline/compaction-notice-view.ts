// A compaction in the conversation (GEN-73, docs/specs/idle-compaction.md); the screens map the
// compaction Item onto this (`screens/compaction-notice-mapping.ts`).

/** One compaction Item: who started it, where it stands and what the provider reported. */
export type CompactionNoticeView = {
  state: 'running' | 'completed' | 'stopped' | 'failed'
  /** `manual`: the user's `/compact`; the others are the app's automatic triggers. */
  trigger: 'manual' | 'onReturn' | 'beforeCacheExpires'
  /** The context before and after, formatted ("29,516"), when the provider reported them. */
  tokens?: { before: string; after: string }
  /** Stopped because a queued message was sent now (T3 Code's Send now). */
  skippedForQueued?: boolean
  /** The provider's failure reason, and its raw output for Details. */
  reason?: string
  details?: string
}
