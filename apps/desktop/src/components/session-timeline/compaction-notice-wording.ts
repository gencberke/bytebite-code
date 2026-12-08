// The words of a compaction notice (GEN-73). Running, completed, the two automatic lines and the
// skipped line are the spec's (after T3 Code); stopped and failed are the drawn variant's.
import type { CompactionNoticeView } from './compaction-notice-view'

export const compactionFailedTitle = 'Context compaction failed'

/** The notice's one line for every state but failed. */
export function compactionLine(view: CompactionNoticeView) {
  if (view.state === 'running') return 'Compacting context…'
  if (view.state === 'stopped')
    return view.skippedForQueued ? 'Skipped compaction to send a queued message' : 'Context compaction stopped'
  const lead =
    view.trigger === 'beforeCacheExpires'
      ? 'Context compacted before the cache expired'
      : view.trigger === 'onReturn'
        ? 'Context compacted before sending'
        : 'Context compacted'
  return view.tokens ? `${lead} · ${view.tokens.before} → ${view.tokens.after} tokens` : lead
}
