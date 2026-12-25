import type { Compaction, CompactionTrigger, HistoryItem } from '@/generated/contracts'
import type { CompactionNoticeView } from '@/components/session-timeline/compaction-notice-view'

const count = new Intl.NumberFormat('en-US')

/** A compaction Item as its notice shows it; tokens only when the provider reported both. */
export function compactionNoticeView(compaction: Compaction, startedAtMs: number): CompactionNoticeView {
  const { tokensBefore, tokensAfter } = compaction
  return {
    state: compaction.state,
    trigger: compaction.trigger,
    ...(compaction.state === 'running' ? { startedAtMs } : {}),
    ...(tokensBefore != null && tokensAfter != null
      ? { tokens: { before: count.format(tokensBefore), after: count.format(tokensAfter) } }
      : {}),
    ...(compaction.failure ? { reason: compaction.failure } : {}),
    ...(compaction.failureDetail ? { details: compaction.failureDetail } : {})
  }
}

/** The app's own compaction: it has no Turn line and stays out of the shell unless it fails (CP5). */
export const automaticCompaction = (trigger: CompactionTrigger | null | undefined) =>
  trigger === 'onReturn' || trigger === 'beforeCacheExpires'

// Codex emits an ordinary completed notice for compaction inside an ongoing Turn.
export const inlineCompaction = (item: HistoryItem) =>
  item.kind === 'notice' &&
  !item.compaction &&
  item.completed &&
  item.text.complete &&
  item.text.preview === 'Context compacted'
