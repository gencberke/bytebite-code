import type { Compaction, CompactionTrigger } from '@/generated/contracts'
import type { CompactionNoticeView } from '@/components/session-timeline/compaction-notice-view'

const count = new Intl.NumberFormat('en-US')

/** A compaction Item as its notice shows it; tokens only when the provider reported both. */
export function compactionNoticeView(compaction: Compaction): CompactionNoticeView {
  const { tokensBefore, tokensAfter } = compaction
  return {
    state: compaction.state,
    trigger: compaction.trigger,
    ...(tokensBefore != null && tokensAfter != null
      ? { tokens: { before: count.format(tokensBefore), after: count.format(tokensAfter) } }
      : {}),
    ...(compaction.skippedForQueued ? { skippedForQueued: true } : {}),
    ...(compaction.failure ? { reason: compaction.failure } : {}),
    ...(compaction.failureDetail ? { details: compaction.failureDetail } : {})
  }
}

/** The app's own compaction: it has no Turn line and stays out of the shell unless it fails (CP5). */
export const automaticCompaction = (trigger: CompactionTrigger | null | undefined) =>
  trigger === 'onReturn' || trigger === 'beforeCacheExpires'
