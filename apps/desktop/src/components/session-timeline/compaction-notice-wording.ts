// The words of a compaction notice (GEN-73, docs/specs/idle-compaction.md, "What is visible").
import type { CompactionNoticeView } from './compaction-notice-view'

export const compactionFailedTitle = 'Context compaction failed'

/** The notice's one line for every state but failed. */
export function compactionLine(view: CompactionNoticeView) {
  // On return the user's message waits for it, so the line says so.
  if (view.state === 'running')
    return view.trigger === 'onReturn' ? 'Compacting context before sending' : 'Compacting context'
  if (view.state === 'stopped') return 'Context compaction stopped'
  const lead =
    view.trigger === 'beforeCacheExpires'
      ? 'Context compacted while you were away'
      : view.trigger === 'onReturn'
        ? 'Context compacted before sending'
        : 'Context compacted'
  return view.tokens ? `${lead} · ${view.tokens.before} → ${view.tokens.after} tokens` : lead
}
