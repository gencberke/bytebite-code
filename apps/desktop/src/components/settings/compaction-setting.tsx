// Settings → Sessions’ "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md), the select
// row recipe of Default permissions. The label, description and options are the spec's (after
// T3 Code).
import { NativeSelect } from '@/components/ui/native-select'
import { SettingsRow } from './settings-rows'

/** `general.idleCompaction` as offered: when the app compacts an idle Session over 200,000 tokens. */
export type IdleCompactionView = 'beforeCacheExpires' | 'onReturn' | 'off'

const modes: { value: IdleCompactionView; label: string }[] = [
  { value: 'beforeCacheExpires', label: "While you're away" },
  { value: 'onReturn', label: 'When you return' },
  { value: 'off', label: 'Never' }
]

export function CompactIdleSessionsRow({
  value,
  onValueChange
}: {
  value: IdleCompactionView
  onValueChange(value: IdleCompactionView): void
}) {
  return (
    <SettingsRow
      label="Compact idle sessions"
      description="Compact sessions over 200,000 tokens before their prompt cache expires, when you return, or never."
    >
      <NativeSelect
        aria-label="Compact idle sessions"
        className="w-64 shrink-0"
        value={value}
        onChange={(event) => {
          const mode = modes.find((entry) => entry.value === event.target.value)
          if (mode) onValueChange(mode.value)
        }}
      >
        {modes.map((entry) => (
          <option key={entry.value} value={entry.value}>
            {entry.label}
          </option>
        ))}
      </NativeSelect>
    </SettingsRow>
  )
}
