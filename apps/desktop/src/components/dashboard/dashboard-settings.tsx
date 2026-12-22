import { ChoiceRow, SettingsGroup, SettingsNote } from '@/components/settings/settings-rows'
export function DashboardSettings({
  minutes,
  onChange,
  error
}: {
  minutes: number
  onChange: (value: number) => void
  error?: string
}) {
  return (
    <SettingsGroup title="Dashboard">
      <ChoiceRow
        label="Automatic recap"
        description="When Dashboard is visible and activity has changed, send recent project summaries and notes to your chosen model. Uses your plan."
        options={{
          '0': 'Off',
          '5': '5 minutes',
          '10': '10 minutes',
          '20': '20 minutes',
          '30': '30 minutes',
          '60': '1 hour',
          '180': '3 hours',
          '300': '5 hours',
          '1440': 'Daily'
        }}
        value={String(minutes)}
        onChange={(v) => onChange(Number(v))}
      />
      {error && <SettingsNote>{error}</SettingsNote>}
    </SettingsGroup>
  )
}
