// Settings → General's "Compact idle sessions" (GEN-73, docs/specs/idle-compaction.md), the select
// row recipe of Default permissions. The label, description and options are the spec's (after
// T3 Code).
import { NativeSelect } from '@/components/ui/native-select'
import { SettingsRow } from './settings-rows'

/** `general.idleCompaction`: when the app compacts an idle Session over 200,000 tokens. */
export type IdleCompactionView = 'onReturn' | 'beforeCacheExpires' | 'off'

const modes: { value: IdleCompactionView; label: string }[] = [
  { value: 'onReturn', label: 'When you return' },
  { value: 'beforeCacheExpires', label: 'Before the cache expires' },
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
      description={
        <>
          <span className="block">
            When to compact an idle session over 200,000 tokens: when you return, just before its prompt cache expires,
            or never.
          </span>
          {value === 'beforeCacheExpires' ? (
            <span className="mt-1 block">
              Only Claude Code reports when its cache expires; Codex and Antigravity compact when you return.
            </span>
          ) : null}
        </>
      }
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
