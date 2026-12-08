// Settings → General's "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md), the select
// row recipe of Default permissions. The label, description and options are the spec's (after
// T3 Code). T3 Code's "Before the cache expires" is offered once it is built (slice 5).
import { NativeSelect } from '@/components/ui/native-select'
import { SettingsRow } from './settings-rows'

/** `general.idleCompaction` as offered: when the app compacts an idle Session over 200,000 tokens. */
export type IdleCompactionView = 'onReturn' | 'off'

const modes: { value: IdleCompactionView; label: string }[] = [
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
      description="When to compact an idle session over 200,000 tokens: when you return, or never. OpenCode sessions are not compacted."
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
