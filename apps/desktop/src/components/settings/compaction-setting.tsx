// Settings → Sessions’ "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md). The label and
// options are the spec's (after T3 Code).
import { ChoiceRow } from './settings-rows'

/** `general.idleCompaction` as offered: when the app compacts an idle Session over 200,000 tokens. */
export type IdleCompactionView = 'beforeCacheExpires' | 'onReturn' | 'off'

export function CompactIdleSessionsRow({
  value,
  onValueChange
}: {
  value: IdleCompactionView
  onValueChange(value: IdleCompactionView): void
}) {
  return (
    <ChoiceRow
      label="Compact idle sessions"
      description="Compacts sessions over 200,000 tokens before their prompt cache expires, when you return, or never."
      value={value}
      options={{ beforeCacheExpires: "While you're away", onReturn: 'When you return', off: 'Never' }}
      onChange={onValueChange}
    />
  )
}
